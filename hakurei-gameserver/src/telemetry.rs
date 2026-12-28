//! Observability core: tracing (console always) + OpenTelemetry export
//! (traces, metrics, and log events) whenever `OTEL_EXPORTER_OTLP_ENDPOINT`
//! is set — the standard env var, so any otel-collector / Jaeger / Grafana
//! endpoint works with zero extra config. Dev runs without the env var stay
//! console-only; the exported spans/events are structured either way.
//!
//! A game's own metrics are plain OTel counters created from the global meter:
//! before `init` they are no-ops, after `init` they export on the periodic
//! OTLP pipeline.

use opentelemetry::global;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::util::SubscriberInitExt;

/// Keeps the OTLP providers alive and flushes them on drop. Bind it in
/// `main` for the process lifetime (e.g. `let _guard = telemetry::init(...)`).
pub struct OtelGuard {
    tracer_provider: Option<SdkTracerProvider>,
    meter_provider: Option<SdkMeterProvider>,
}

impl Drop for OtelGuard {
    fn drop(&mut self) {
        if let Some(tp) = &self.tracer_provider {
            let _ = tp.shutdown();
        }
        if let Some(mp) = &self.meter_provider {
            let _ = mp.shutdown();
        }
    }
}

/// `filter` says what to log unless `RUST_LOG` does. Install the global tracing subscriber (fmt + optional OTLP layer) and the
/// global meter provider. Returns a guard to keep alive for the process
/// lifetime.
pub fn init(service_name: &'static str, filter: &str) -> OtelGuard {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(filter));
    let fmt = tracing_subscriber::fmt::layer();

    let (tracer_provider, meter_provider) = if std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .map(|v| v.trim().is_empty())
        .unwrap_or(true)
    {
        // No collector configured: stay console-only (don't dial
        // localhost:4318 and flood stderr with export errors — see playtest
        // diagnostics). The OTLP layer is only stood up when the standard env
        // var names a real endpoint.
        (None, None)
    } else {
        match init_otlp(service_name) {
            Ok((tp, mp)) => (Some(tp), Some(mp)),
            Err(e) => {
                eprintln!("otel: OTLP init failed, continuing console-only: {e}");
                (None, None)
            }
        }
    };

    match &tracer_provider {
        Some(tp) => tracing_subscriber::registry()
            .with(filter)
            .with(fmt)
            .with(tracing_opentelemetry::layer().with_tracer(tp.tracer(service_name)))
            .init(),
        None => tracing_subscriber::registry().with(filter).with(fmt).init(),
    }

    OtelGuard {
        tracer_provider,
        meter_provider,
    }
}

fn init_otlp(
    service_name: &'static str,
) -> Result<(SdkTracerProvider, SdkMeterProvider), opentelemetry_otlp::ExporterBuildError> {
    use opentelemetry_otlp::{MetricExporterBuilder, SpanExporterBuilder};
    use opentelemetry_sdk::Resource;

    let resource = Resource::builder().with_service_name(service_name).build();

    let tracer_provider = SdkTracerProvider::builder()
        .with_batch_exporter(SpanExporterBuilder::new().build()?)
        .with_resource(resource.clone())
        .build();

    let meter_provider = SdkMeterProvider::builder()
        .with_resource(resource)
        .with_periodic_exporter(MetricExporterBuilder::new().build()?)
        .build();
    global::set_meter_provider(meter_provider.clone());

    Ok((tracer_provider, meter_provider))
}
