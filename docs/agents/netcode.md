# Netcode

Authoritative world-sim transport (spec #1 / ADR-003/005). Single seam, thin
client. Documented contract; the sim actor lives in `hakurei-core` (`World` with
`#[messages]` `apply`/`snapshot`).

## Transport

- gRPC + Tonic (`hakurei-server`). Proto:
  `hakurei-server/proto/world/world.proto`.
- Server binary: `hakurei-server/src/main.rs` (`--addr`, default
  `0.0.0.0:50051`).
- One service, two RPCs.

## `WorldService`

### `Keepalive(KeepaliveRequest) -> KeepaliveResponse`

Read-only liveness probe. Returns `KeepaliveResponse { tick }` to prove the
actor is alive and responsive. Never mutates world state — no command, no event,
no delta.

### `Watch(WatchRequest) -> stream WatchResponse`

Server-streaming. First message is a full `World` snapshot; every subsequent
message is one `Event` delta. Clients hold a read-only projection rebuilt from
these — they never hold authoritative state.

## Server model

- Authoritative state lives in a `kameo` actor (`World`, in `hakurei-core` —
  ADR-003). The server holds an `ActorRef` and calls `ask(Snapshot)` for
  read-only RPCs. Commands (future #2) wrap `ask(Apply)` and emit deltas.
- Deltas fan out via a `broadcast::Sender<Event>`; each `Watch` subscribes, gets
  a snapshot, then live events through an `mpsc` bridge.

## Invariants

- `Keepalive` (read-only) → `KeepaliveResponse`. Commands (future) → delta via
  `Watch`. These are the only wire paths; nothing else moves world state.
- The command seam (`apply` message on `World`) is pure/testable in-process
  without the server (see `hakurei-core/tests`).

## Ceilings (`ponytail:`)

- **Single `World` actor** (ADR-001). Upgrade path: zone-based sharding, each
  zone an independent `World`.
- **`broadcast::channel(256)` is wired** — `Apply` emits events, `Watch` streams
  them live to subscribers. The greyboxing ceiling is resolved.
- **No persistence** (ADR-004 deferred). World resets on restart. Snapshot or
  append the command log to Postgres later; sim does not change.
- **No client prediction** yet. Add only for cosmetic movement; spell resolution
  stays server-authoritative regardless.
- **Thin-client event rendering.** The Bevy client applies `Moved`/`Damage`/
  `TurnEnded` to its projection; `SpellCast`/`StatusApplied`/`Rejected` are
  received but not yet visually rendered (HP bars, cast VFX). Add when the UI
  layer needs them.

## Smoke

`cargo run -p hakurei-server --example smoke` — starts nothing, calls
`keepalive` (through the actor), asserts `alive tick=N`. (Server must be
running.)
