//! Observability through `tracing` and OpenTelemetry. The console always gets the
//! logs. Traces, metrics and logs also go out over OTLP once the standard
//! variables name an endpoint; without one, nothing dials out.
//!
//! A game's own metrics are plain OTel counters created from the global meter:
//! before `init` they are no-ops, after `init` they export on the periodic
//! OTLP pipeline.

use opentelemetry::global;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{
    ExporterBuildError, LogExporterBuilder, MetricExporterBuilder, SpanExporterBuilder,
};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;

use crate::flags::EVALUATIONS;

/// Keeps the OTLP providers alive and flushes them on drop. Bind it in
/// `main` for the process lifetime (e.g. `let _guard = telemetry::init(...)`).
#[derive(Default)]
pub struct OtelGuard {
    traces: Option<SdkTracerProvider>,
    metrics: Option<SdkMeterProvider>,
    logs: Option<SdkLoggerProvider>,
}

impl Drop for OtelGuard {
    fn drop(&mut self) {
        if let Some(traces) = &self.traces {
            let _ = traces.shutdown();
        }
        if let Some(metrics) = &self.metrics {
            let _ = metrics.shutdown();
        }
        if let Some(logs) = &self.logs {
            let _ = logs.shutdown();
        }
    }
}

/// Install the global tracing subscriber and the OTLP pipelines. `filter` says
/// what to log unless `RUST_LOG` does. Returns a guard to keep alive for the
/// process lifetime.
pub fn init(service_name: &'static str, filter: &str) -> OtelGuard {
    let otel = OtelGuard::from_env(service_name).unwrap_or_else(|e| {
        eprintln!("otel: OTLP init failed, continuing console-only: {e}");
        OtelGuard::default()
    });
    if let Some(metrics) = &otel.metrics {
        global::set_meter_provider(metrics.clone());
    }
    global::set_text_map_propagator(TraceContextPropagator::new());

    let logged = || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(filter));
    // Which flags decided a request belongs to its trace. In the logs it would
    // drown everything else, because every client asks for all flags all the time.
    let flags = format!("{EVALUATIONS}=debug").parse().expect("a directive");
    let traces = otel.traces.as_ref().map(|traces| {
        tracing_opentelemetry::layer()
            .with_tracer(traces.tracer(service_name))
            .with_filter(logged().add_directive(flags))
    });
    let logs = otel.logs.as_ref();
    let logs = logs.map(|logs| OpenTelemetryTracingBridge::new(logs).with_filter(logged()));
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_filter(logged()))
        .with(traces)
        .with(logs)
        .init();
    otel
}

/// A variable that is set to something. The specification treats an empty one as
/// unset.
fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Whether the standard variables ask to export `signal`, such as `TRACES`.
fn exports(signal: &str, var: impl Fn(&str) -> Option<String>) -> bool {
    let is = |name: &str, value| var(name).is_some_and(|v| v.trim().eq_ignore_ascii_case(value));
    let endpoint = var(&format!("OTEL_EXPORTER_OTLP_{signal}_ENDPOINT"))
        .or_else(|| var("OTEL_EXPORTER_OTLP_ENDPOINT"));
    endpoint.is_some()
        && !is("OTEL_SDK_DISABLED", "true")
        && !is(&format!("OTEL_{signal}_EXPORTER"), "none")
}

impl OtelGuard {
    fn from_env(service_name: &'static str) -> Result<Self, ExporterBuildError> {
        let mut resource = Resource::builder();
        // `OTEL_SERVICE_NAME` and `OTEL_RESOURCE_ATTRIBUTES` win over our name.
        let detected = Resource::builder().build();
        let named = detected.get(&"service.name".into());
        if named.is_none_or(|name| name.as_str().starts_with("unknown_service")) {
            resource = resource.with_service_name(service_name);
        }
        let resource = resource.build();

        let mut otel = Self::default();
        if exports("TRACES", var) {
            let traces = SdkTracerProvider::builder()
                .with_batch_exporter(SpanExporterBuilder::new().build()?)
                .with_resource(resource.clone());
            otel.traces = Some(traces.build());
        }
        if exports("METRICS", var) {
            let metrics = SdkMeterProvider::builder()
                .with_periodic_exporter(MetricExporterBuilder::new().build()?)
                .with_resource(resource.clone());
            otel.metrics = Some(metrics.build());
        }
        if exports("LOGS", var) {
            let logs = SdkLoggerProvider::builder()
                .with_batch_exporter(LogExporterBuilder::new().build()?)
                .with_resource(resource);
            otel.logs = Some(logs.build());
        }
        Ok(otel)
    }
}

#[cfg(test)]
mod tests {
    use super::exports;

    #[test]
    fn the_standard_variables_choose_what_is_exported() {
        let asks = |set: &'static [(&str, &str)], signal| {
            let var = |name: &str| {
                let found = set.iter().find(|(n, _)| *n == name);
                found.map(|(_, value)| value.to_string())
            };
            exports(signal, var)
        };
        assert!(!asks(&[], "TRACES"));
        const ALL: (&str, &str) = ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://c:4318");
        assert!(asks(&[ALL], "LOGS"));
        assert!(!asks(&[ALL, ("OTEL_LOGS_EXPORTER", "none")], "LOGS"));
        assert!(asks(&[ALL, ("OTEL_LOGS_EXPORTER", "none")], "TRACES"));
        assert!(!asks(&[ALL, ("OTEL_SDK_DISABLED", "true")], "TRACES"));
        let one = &[(
            "OTEL_EXPORTER_OTLP_METRICS_ENDPOINT",
            "http://c:4318/v1/metrics",
        )];
        assert!(asks(one, "METRICS") && !asks(one, "TRACES"));
    }
}
