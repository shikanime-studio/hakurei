//! Feature flags through OpenFeature, so that whoever runs the game can switch
//! a part of it off without a new build.
//!
//! The server evaluates the flags itself. Their definitions come from a file, or
//! from a flagd that streams them, and changes apply without a restart. A flag
//! that nobody defined is on: a game without any setup has all its features.

use std::sync::Arc;

use open_feature::provider::FeatureProvider;
use open_feature::{
    Client, EvaluationContext, EvaluationDetails, EvaluationError, EvaluationErrorCode, Hook,
    HookContext, HookHints, OpenFeature, Value,
};
use open_feature_flagd::{FlagdOptions, FlagdProvider};
use opentelemetry::metrics::Counter;
use opentelemetry::{KeyValue, global};

/// The `tracing` target of the evaluation events. Traces always have them, logs
/// only if `RUST_LOG` asks for them.
pub(crate) const EVALUATIONS: &str = "feature_flag";

/// Answers whether a feature is on. The default has every feature on.
#[derive(Clone, Default)]
pub struct Flags(Option<Arc<Client>>);

impl Flags {
    /// Read the variables of flagd's OpenFeature providers. Without
    /// `FLAGD_OFFLINE_FLAG_SOURCE_PATH` (a file) or `FLAGD_RESOLVER` (`file` or
    /// `in-process`), every feature is on. A source that cannot be read is an
    /// error, or a feature that was switched off would come back.
    pub async fn from_env() -> Result<Self, String> {
        let resolver = std::env::var("FLAGD_RESOLVER").ok();
        let file = std::env::var_os("FLAGD_OFFLINE_FLAG_SOURCE_PATH");
        match resolver.as_deref().map(str::to_lowercase).as_deref() {
            None if file.is_none() => return Ok(Self::default()),
            None | Some("file" | "offline" | "in-process" | "inprocess") => {}
            Some(other) => {
                return Err(format!(
                    "FLAGD_RESOLVER={other}: only file and in-process are supported"
                ));
            }
        }
        let provider = FlagdProvider::new(FlagdOptions::default()).await;
        let provider = provider.map_err(|e| format!("feature flags: {e}"))?;
        Ok(Self::new(provider).await)
    }

    /// Ask any OpenFeature provider.
    pub async fn new(provider: impl FeatureProvider) -> Self {
        // Not the global instance: two servers in one process keep apart.
        let mut api = OpenFeature::default();
        api.set_provider(provider).await;
        Self(Some(Arc::new(
            api.create_client().with_hook(Telemetry::new()),
        )))
    }

    /// Whether the flag `key` is on for `subject`, who is its targeting key. On,
    /// if nobody defined the flag or its definition cannot be used.
    pub async fn is_on(&self, key: &str, subject: &str) -> bool {
        let Some(client) = &self.0 else {
            return true;
        };
        let context = EvaluationContext::default().with_targeting_key(subject);
        match client.get_bool_value(key, Some(&context), None).await {
            Ok(on) => on,
            Err(e) if e.code == EvaluationErrorCode::FlagNotFound => true,
            Err(e) => {
                let why = e.message.unwrap_or_default();
                tracing::warn!(flag = key, code = %e.code, why, "flag is unusable, so it is on");
                true
            }
        }
    }
}

/// Reports every evaluation: as counters, named as in OpenFeature's own metrics
/// hooks, and as the event `feature_flag.evaluation` of OpenTelemetry. The event
/// leaves out the targeting key, because it identifies a person.
struct Telemetry {
    requests: Counter<u64>,
    successes: Counter<u64>,
    errors: Counter<u64>,
}

impl Telemetry {
    fn new() -> Self {
        let meter = global::meter("gameserver");
        let counter = |name| meter.u64_counter(name).build();
        Self {
            requests: counter("feature_flag.evaluation_requests_total"),
            successes: counter("feature_flag.evaluation_success_total"),
            errors: counter("feature_flag.evaluation_error_total"),
        }
    }
}

/// What every report says about a flag.
fn labels(context: &HookContext<'_>) -> Vec<KeyValue> {
    let provider = context.provider_metadata.name.clone();
    vec![
        KeyValue::new("feature_flag.key", context.flag_key.to_string()),
        KeyValue::new("feature_flag.provider.name", provider),
    ]
}

#[async_trait::async_trait]
impl Hook for Telemetry {
    async fn before<'a>(
        &self,
        context: &HookContext<'a>,
        _hints: Option<&'a HookHints>,
    ) -> Result<Option<EvaluationContext>, EvaluationError> {
        self.requests.add(1, &labels(context));
        Ok(None)
    }

    async fn after<'a>(
        &self,
        context: &HookContext<'a>,
        details: &EvaluationDetails<Value>,
        _hints: Option<&'a HookHints>,
    ) -> Result<(), EvaluationError> {
        let variant = details.variant.as_deref();
        // The conventions want the value only from providers without variants.
        let value = details.value.as_bool().filter(|_| variant.is_none());
        let reason = details.reason.clone().unwrap_or_default();
        let reason = reason.to_string().to_lowercase();
        tracing::debug!(
            name: "feature_flag.evaluation",
            target: EVALUATIONS,
            {
            feature_flag.key = context.flag_key,
            feature_flag.provider.name = context.provider_metadata.name,
            feature_flag.result.variant = variant,
            feature_flag.result.value = value,
            feature_flag.result.reason = reason,
            },
            "feature_flag.evaluation"
        );
        let mut labels = labels(context);
        if let Some(variant) = variant {
            let variant = variant.to_string();
            labels.push(KeyValue::new("feature_flag.result.variant", variant));
        }
        labels.push(KeyValue::new("feature_flag.result.reason", reason));
        self.successes.add(1, &labels);
        Ok(())
    }

    async fn error<'a>(
        &self,
        context: &HookContext<'a>,
        error: &EvaluationError,
        _hints: Option<&'a HookHints>,
    ) {
        let kind = match &error.code {
            EvaluationErrorCode::General(_) => "general".to_string(),
            code => code.to_string().to_lowercase(),
        };
        tracing::debug!(
            name: "feature_flag.evaluation",
            target: EVALUATIONS,
            {
            feature_flag.key = context.flag_key,
            feature_flag.provider.name = context.provider_metadata.name,
            feature_flag.result.reason = "error",
            error.type = kind,
            feature_flag.error.message = error.message,
            },
            "feature_flag.evaluation"
        );
        let mut labels = labels(context);
        labels.push(KeyValue::new("error.type", kind));
        self.errors.add(1, &labels);
    }

    async fn finally<'a>(
        &self,
        _context: &HookContext<'a>,
        _details: &EvaluationDetails<Value>,
        _hints: Option<&'a HookHints>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    async fn becomes(flags: &Flags, key: &str, on: bool) {
        for _ in 0..100 {
            if flags.is_on(key, "a").await == on {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{key} never became {on}");
    }

    fn flag(on: &str, more: &str) -> String {
        format!(
            r#"{{"state": "ENABLED", "variants": {{"on": true, "off": false}},
                "defaultVariant": "{on}"{more}}}"#
        )
    }

    // Threads, because the file watcher blocks one.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_switches_features_while_the_server_runs() {
        let dir = std::env::temp_dir().join(format!("flags-{}", rand::random::<u32>()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("flags.json");
        let write = |flags: &str| {
            std::fs::write(&path, format!(r#"{{"flags": {{{flags}}}}}"#)).unwrap();
        };
        let only_b =
            r#", "targeting": {"if": [{"==": [{"var": "targetingKey"}, "b"]}, "on", "off"]}"#;
        write(&format!(
            r#""chat": {}, "trading": {}, "guilds": {{"state": "ENABLED",
                "variants": {{"off": "off"}}, "defaultVariant": "off"}}"#,
            flag("off", ""),
            flag("off", only_b),
        ));
        let provider = FlagdProvider::new(FlagdOptions {
            resolver_type: open_feature_flagd::ResolverType::File,
            source_configuration: Some(path.display().to_string()),
            cache_settings: None,
            ..Default::default()
        });
        let flags = Flags::new(provider.await.unwrap()).await;

        assert!(!flags.is_on("chat", "a").await);
        assert!(flags.is_on("unheard-of", "a").await);
        assert!(flags.is_on("guilds", "a").await, "a text is not a switch");
        assert!(!flags.is_on("trading", "a").await);
        assert!(flags.is_on("trading", "b").await, "one player alone");

        write(&format!(r#""chat": {}"#, flag("on", "")));
        becomes(&flags, "chat", true).await;
        write(&format!(r#""chat": {}"#, flag("off", "")));
        becomes(&flags, "chat", false).await;
        std::fs::write(&path, "not JSON").unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            !flags.is_on("chat", "a").await,
            "a broken file changes nothing"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn without_a_source_everything_is_on() {
        assert!(Flags::default().is_on("chat", "a").await);
    }
}
