//! The game's metrics: OTel counters created from the global meter that
//! `hakurei_gameserver::telemetry` sets up. They are no-ops before that.

use opentelemetry::global;
use opentelemetry::metrics::Counter;

/// Business metrics. Create once per process; counters are no-ops when the
/// meter provider is not set (dev runs without OTLP).
pub fn metrics() -> Metrics {
    let meter = global::meter("hakurei");
    Metrics {
        commands: meter.u64_counter("hakurei.commands").build(),
        battles_ended: meter.u64_counter("hakurei.battles_ended").build(),
        watch_streams: meter.u64_counter("hakurei.watch_streams").build(),
        errors: meter.u64_counter("hakurei.errors").build(),
    }
}

pub struct Metrics {
    /// Commands applied to the world sim, labelled by kind (move / cast /
    /// end_turn) and whether the client was in dev mode.
    pub commands: Counter<u64>,
    /// Battles that reached an end state, labelled by winner faction.
    pub battles_ended: Counter<u64>,
    /// Watch streams opened by clients.
    pub watch_streams: Counter<u64>,
    /// Non-recoverable request/actor failures, labelled by operation.
    pub errors: Counter<u64>,
}

/// Convenience: `KeyValue::new("kind", "move")` without the long path.
pub fn kv(k: &'static str, v: impl Into<opentelemetry::Value>) -> opentelemetry::KeyValue {
    opentelemetry::KeyValue::new(k, v)
}
