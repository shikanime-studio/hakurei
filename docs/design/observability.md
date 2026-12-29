# Observability (OTel, logging, metrics)

Telemetry is a first-class part of the dev cycle: every request seam emits
structured logs and, when an OTLP endpoint is configured, traces + metrics flow
to it automatically. Zero-config dev runs stay console-only — nothing needs to
be running to develop.

## Signals

| Signal  | What                                                                          |
| ------- | ----------------------------------------------------------------------------- |
| Traces  | One span for each gRPC call, and `battle.play` for a player's command         |
| Metrics | `rpc.server.call.duration` by method and status, and the counters below       |
| Logs    | Everything written with `tracing`, tied to the trace of its call              |

Calls follow OpenTelemetry's
[conventions for RPC](https://opentelemetry.io/docs/specs/semconv/rpc/). A span is
an error only if the server is at fault, so a refused move is not one. The span of
a stream ends with the stream, as `CANCELLED` if the client left. A name that no
service has is counted as `_OTHER`. A call that took so long that the server gave
up on it is `CANCELLED` with the error `timeout`. Health checks are left out,
because Kubernetes asks every few seconds.

Counters: `hakurei.commands{kind}`, `hakurei.battles_ended{winner_faction}`,
`hakurei.watch_streams`, `hakurei.errors{op}`, `gameserver.storage_errors`, and
`gameserver.broken_rooms` for rooms that failed so often that they rest
(ADR-0017). Kameo logs every panic of an actor as an error.

A caller's `traceparent` header continues its trace, also when one server passes a
call on to another. Players can send that header too: let the gateway in front of a
public server remove it.

## Feature flags

Each evaluation counts in `feature_flag.evaluation_requests_total`, and in
`feature_flag.evaluation_success_total` or `feature_flag.evaluation_error_total`,
the names of OpenFeature's own hooks. `flag_not_found` errors name features that
the flag file lacks.

Each is also a
[`feature_flag.evaluation`](https://opentelemetry.io/docs/specs/semconv/feature-flags/feature-flags-events/)
event on the span of its call, so a trace shows which flag refused a request. In
the logs these events are off, because every client asks for all flags every 10
seconds. `RUST_LOG=info,feature_flag=debug` turns them on. They leave out
`feature_flag.context.id`, because the targeting key identifies a player.

## Enabling OTLP export

Nothing is exported until a standard variable names an endpoint:

```sh
export OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4318
cargo run -p hakurei-server
```

| Variable                                       | Effect                                      |
| ---------------------------------------------- | ------------------------------------------- |
| `OTEL_EXPORTER_OTLP_ENDPOINT`                  | Where to; also one for each signal          |
| `OTEL_EXPORTER_OTLP_PROTOCOL`                  | `http/protobuf` (default, 4318) or `grpc` (4317) |
| `OTEL_{TRACES,METRICS,LOGS}_EXPORTER=none`     | Leave one signal out                        |
| `OTEL_SDK_DISABLED=true`                       | Export nothing                              |
| `OTEL_SERVICE_NAME`, `OTEL_RESOURCE_ATTRIBUTES` | Who we are; `hakurei-server` if unset      |
| `OTEL_TRACES_SAMPLER`, `OTEL_TRACES_SAMPLER_ARG` | Keep a share of the traces; all if unset  |

If something already collects the logs from standard output, set
`OTEL_LOGS_EXPORTER=none`, or they arrive twice.

Clients poll, so there are many traces. For many players, use
`OTEL_TRACES_SAMPLER=parentbased_traceidratio` with `OTEL_TRACES_SAMPLER_ARG=0.05`.
Metrics count every call either way.

## Logging filters

`RUST_LOG` filters the console, the exported logs and the spans (default:
`hakurei_server=debug,hakurei_gameserver=debug,info`). The fields of an event
become attributes in the collector.

The client (`hakurei-app`) does not export anything yet.

## Local quick check

```sh
docker run -d --name otel -p 4318:4318 otel/opentelemetry-collector-contrib
OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4318 cargo run -p hakurei-server
# then play a battle; metrics/traces land in the collector's logs
```
