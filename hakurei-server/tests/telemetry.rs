//! What the server tells OpenTelemetry about a call. One test, because the
//! providers are global.

mod common;

use std::time::Duration;

use common::*;
use hakurei_server::ServerState;
use hakurei_server::cluster::{self, Cluster};
use hakurei_server::world::battle_service_client::BattleServiceClient;
use hakurei_server::world::feature_service_client::FeatureServiceClient;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::{
    Feature, GetFeaturesRequest, GetStateRequest, SelectCharacterRequest, SubscribeRequest,
};
use opentelemetry::global;
use opentelemetry::trace::{SpanKind, Status, TracerProvider as _};
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, SdkMeterProvider};
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
use tonic::{Code, Request};
use tracing_subscriber::prelude::*;

const TRACE: &str = "0af7651916cd43dd8448eb211c80319c";

fn label(span: &SpanData, key: &str) -> Option<String> {
    let found = span.attributes.iter().find(|kv| kv.key.as_str() == key);
    found.map(|kv| kv.value.to_string())
}

#[tokio::test]
async fn every_call_is_a_span_and_a_duration() {
    let spans = InMemorySpanExporter::default();
    let tracer = SdkTracerProvider::builder()
        .with_simple_exporter(spans.clone())
        .build();
    let measured = InMemoryMetricExporter::default();
    let meter = SdkMeterProvider::builder()
        .with_periodic_exporter(measured.clone())
        .build();
    global::set_meter_provider(meter.clone());
    global::set_text_map_propagator(TraceContextPropagator::new());
    tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(tracer.tracer("test")))
        .init();

    let switches = Switches::default();
    switches.set(Feature::Chat, false);
    let features = switches.features().await;
    let mut server = ServerState::with_features(None, Duration::ZERO, Cluster::alone(), features);
    server.practice_scenario = Some("skirmish".into());
    let (addr, _running) = hakurei_server::serve_ephemeral(&server).await.unwrap();
    let url = format!("http://{addr}");

    let mut ask = Request::new(GetFeaturesRequest {});
    let parent = format!("00-{TRACE}-b7ad6b7169203331-01");
    ask.metadata_mut()
        .insert("traceparent", parent.parse().unwrap());
    let mut client = FeatureServiceClient::connect(url.clone()).await.unwrap();
    client.get_features(ask).await.unwrap();

    let start = SelectCharacterRequest {
        class: REIMU,
        ..Default::default()
    };
    let lobby = server.lobby_service();
    let started = lobby.select_character(req("a", start)).await;
    let battle_id = started.unwrap().into_inner().battle_id;
    let mut battles = BattleServiceClient::connect(url).await.unwrap();
    let nothing = GetStateRequest { battle_id: 1 };
    let missing = battles.get_state(nothing).await.unwrap_err();
    assert_eq!(missing.code(), Code::NotFound);
    let watch = SubscribeRequest { battle_id };
    let mut watched = battles.subscribe(watch).await.unwrap().into_inner();
    watched.message().await.unwrap().unwrap();
    drop(watched);

    let find = async |name: &str| {
        for _ in 0..100 {
            let ended = spans.get_finished_spans().unwrap();
            if let Some(span) = ended.into_iter().find(|span| span.name == name) {
                return span;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no span {name}");
    };
    let code = "rpc.response.status_code";
    let asked = find("world.FeatureService/GetFeatures").await;
    assert_eq!(asked.span_kind, SpanKind::Server);
    assert_eq!(asked.span_context.trace_id().to_string(), TRACE);
    assert_eq!(label(&asked, code).as_deref(), Some("OK"));
    let evaluations = asked.events.iter();
    let chat = evaluations
        .map(|event| format!("{:?}", event.attributes))
        .find(|labels| labels.contains("\"chat\""));
    assert!(chat.unwrap().contains("feature_flag.result.reason"));
    let refused = find("world.BattleService/GetState").await;
    assert_eq!(label(&refused, code).as_deref(), Some("NOT_FOUND"));
    assert_eq!(refused.status, Status::Unset, "not the server's fault");
    let left = find("world.BattleService/Subscribe").await;
    assert_eq!(label(&left, code).as_deref(), Some("CANCELLED"));

    meter.force_flush().unwrap();
    let exported = measured.get_finished_metrics().unwrap();
    let metrics = exported.iter().flat_map(|all| all.scope_metrics());
    let duration = metrics
        .flat_map(|scope| scope.metrics())
        .find(|metric| metric.name() == "rpc.server.call.duration")
        .unwrap();
    let AggregatedMetrics::F64(MetricData::Histogram(calls)) = duration.data() else {
        panic!("not a histogram");
    };
    assert_eq!(calls.data_points().count(), 3);

    // A call that is passed on to another server stays in its trace.
    let span = tracing::info_span!("caller");
    let passed_on = span.in_scope(|| cluster::forward(Request::new(())));
    assert!(passed_on.metadata().contains_key("traceparent"));
}
