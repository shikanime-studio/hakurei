# Observability (OTel, logging, metrics)

Telemetry is a first-class part of the dev cycle: every request seam emits
structured logs and, when an OTLP endpoint is configured, traces + metrics flow
to it automatically. Zero-config dev runs stay console-only — nothing needs to
be running to develop.

## Signals

| Signal           | Source                              | Examples                                                                                                         |
| ---------------- | ----------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| Logs / traces    | `tracing` spans: `battle.play`      | command latency, command mix, failures                                                                           |
| Business metrics | OTel counters from `obs::metrics()` and the SDK | `hakurei.commands{kind}`, `hakurei.battles_ended{winner_faction}`, `hakurei.watch_streams`, `hakurei.errors{op}`, `gameserver.storage_errors` |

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

`RUST_LOG` filters the console/OTLP log level (default:
`hakurei_server=debug,hakurei_gameserver=debug,info`). Everything emitted with `tracing` is structured — fields become
span/log attributes in the collector, so filtering and correlation work
server-side, not just in the terminal.

## Instrumentation seams (hakurei-server)

- `battle.play` — span per player command, counter by kind, error counter when
  the command could not be saved
- `Subscribe` — counter per opened stream
- `BattleRules::settled` — `battles_ended` counter when the save that ends a
  battle succeeds
- Room actor, in `hakurei-gameserver` — `gameserver.storage_errors` counter and
  an error log when a room cannot be saved or loaded, `gameserver.broken_rooms`
  when a room failed so often that it rests (ADR-0017). Kameo logs every panic of
  an actor as an error

The client (`hakurei-app`) does not export OTLP; that is a follow-up (the server
is the authoritative data path today).

## Local quick check

```sh
docker run -d --name otel -p 4317:4317 otel/opentelemetry-collector-contrib
cargo run -p hakurei-server
# then play a battle; metrics/traces land in the collector's logs
```
