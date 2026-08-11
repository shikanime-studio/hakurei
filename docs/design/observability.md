# Observability (OTel, logging, metrics)

Telemetry is a first-class part of the dev cycle: every request seam emits
structured logs and, when an OTLP endpoint is configured, traces + metrics flow
to it automatically. Zero-config dev runs stay console-only — nothing needs to
be running to develop.

## Signals

| Signal           | Source                                                                  | Examples                                                                                                         |
| ---------------- | ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| Logs / traces    | `tracing` spans: `world.apply`, `world.watch`, `world.reset`, ai driver | apply latency, command mix, AI turns, failures                                                                   |
| Business metrics | OTel counters from `obs::metrics()`                                     | `hakurei.commands{kind}`, `hakurei.battles_ended{winner_faction}`, `hakurei.watch_streams`, `hakurei.errors{op}` |

## Enabling OTLP export

The standard OpenTelemetry env var switches it on — no code changes, no flags:

```sh
# any otel-collector / Jaeger / Grafana endpoint works:
export OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4317
export OTEL_SERVICE_NAME=hakurei-server   # default: hakurei-server
cargo run -p hakurei-server
```

Transport and protocol follow the standard `OTEL_EXPORTER_OTLP_PROTOCOL` (gRPC
by default; HTTP binary/json supported by the exporter). Resource attributes are
attached automatically (`service.name` etc.).

## Logging filters

`RUST_LOG` filters the console/OTLP log level (`hakurei_server=debug,info`
default). Everything emitted with `tracing` is structured — fields become
span/log attributes in the collector, so filtering and correlation work
server-side, not just in the terminal.

## Instrumentation seams (hakurei-server)

- `apply` — span per command, counter by kind, error counter on failure
- `watch` — span per stream, counter on open
- `reset` — span per reset
- AI driver — debug events per turn, `battles_ended` counter on `BattleEnded`,
  error counters on actor failures

The client (`hakurei-app`) logs through Bevy's tracing subscriber; OTLP export
from the client is a follow-up (the server is the authoritative data path
today).

## Local quick check

```sh
docker run -d --name otel -p 4317:4317 otel/opentelemetry-collector-contrib
cargo run -p hakurei-server
# then play a battle; metrics/traces land in the collector's logs
```
