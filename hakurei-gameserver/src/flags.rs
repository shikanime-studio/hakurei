//! Feature flags through OpenFeature, so that whoever runs the game can switch
//! a part of it off without a new build.
//!
//! The server evaluates the flags itself. Their definitions come from a file, or
//! from a flagd that streams them, and changes apply without a restart. A flag
//! that nobody defined is on: a game without any setup has all its features.

use std::sync::Arc;

use open_feature::provider::FeatureProvider;
use open_feature::{Client, EvaluationContext, EvaluationErrorCode, OpenFeature};
use open_feature_flagd::{FlagdOptions, FlagdProvider};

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
        Self(Some(Arc::new(api.create_client())))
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
