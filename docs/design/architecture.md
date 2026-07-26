# Technical Architecture

> Authoritative world simulation for a single-universe Touhou MMO with
> Dofus-like tactical combat. Derived from issue #1, issues #2–#5, and ADRs
> #001–#005.

## 1. Overview

One shared Gensokyo (**ADR-001**: single authoritative world sim, no sharding)
driven by a pure, deterministic core:
`step(state, command) -> (state, Vec<Event>)`. Combat mechanics are a reskin of
Dofus (**ADR-002**): turn-based, isometric tactical grid, AP/MP economy,
spellcards as abilities. Clients are thin viewers; the server owns all state.

## 2. Crate topology

From the workspace root `Cargo.toml`:

- `hakurei-core` — domain + actors. Currently exports `presence` (Phoenix-style
  online tracking). The combat `World` sim (#2) is a **new** module here.
- `hakurei-server` — Tonic gRPC server (ADR-005). Currently `WorldService` wraps
  the _presence_ tree; it must be re-pointed at the combat `World` actor.
- `hakurei-app` — Bevy thin client (ADR-005). Currently a camera stub.

## 3. The `step` seam (the only testable invariant)

From issue #2, verbatim contract:

> `step(state, command) -> (state, Vec<Event>)`: pure data + a contract that is
> deterministic (same input -> same output). No behavior beyond threading state
> through.

- Illegal command returns **unchanged state + `Event::Rejected`**.
- Same `(seed, command)` always yields identical `(state, events)` — the ADR-002
  invariant from issue #1.

This seam is exercised in-process; no server required (see
`docs/agents/netcode.md`).

## 4. Seam reconciliation (key)

The repo today is inconsistent with the spec:

- `hakurei-core/src/lib.rs` exports only `presence::{...}` (who is online).
- `hakurei-server/proto/world/world.proto` defines `World { tick }` as a
  placeholder; `WorldService` aggregates _presence channel_ revisions into that
  tick.

**Resolution (per `docs/agents/netcode.md`):** the combat `World` (#2) becomes a
new `hakurei-core/src/world/` module — a Kameo actor (ADR-003) owning the
authoritative `World`, exposing `apply`/`snapshot` messages. `hakurei-server`
wraps that actor via `ask(Apply)` / `ask(Snapshot)`, and `watch` streams real
`Event` deltas over `broadcast::Sender<Event>`. The proto `World`/`Event` grow
to mirror the real types (see `data-model.md` §9). Presence stays as a separate
concern layered on top (online tracking), not the combat sim.

## 5. Server model

- Authoritative state lives in a Kameo `World` actor (ADR-003) inside
  `hakurei-core`.
- Server holds an `ActorRef<World>`; `ask(Snapshot)` for read-only RPCs,
  `ask(Apply)` wraps a `Command` and emits `Event` deltas.
- Deltas fan out via `broadcast::Sender<Event>`; each `Watch` subscriber gets a
  snapshot then live events (netcode.md). `Keepalive` is read-only liveness.

## 6. Client model

- `hakurei-app` (Bevy) is a thin viewer. It holds a **read-only projection**
  rebuilt from `Watch` deltas and never authoritative state.
- A background tokio runtime (separate OS thread) owns the gRPC connection:
  calls `Watch()` (snapshot + event stream → Bevy via channels) and `Apply()`
  (Bevy keyboard → outgoing commands).
- Keyboard controls (entity 0 — Reimu): WASD/arrows move one cell, Space ends
  turn.
- Entity sprites are spawned/despawned/moved to match the projection each frame;
  faction-coloured cubes on a 10×10 tile grid.
- No client prediction yet; spell resolution stays server-authoritative
  regardless (netcode.md ceiling).

## 7. ADR cross-reference

| ADR | Decision                                          | Status                  |
| --- | ------------------------------------------------- | ----------------------- |
| 001 | Single authoritative world sim, no sharding       | Accepted                |
| 002 | Dofus as mechanical baseline (reskin, not invent) | Accepted                |
| 003 | Authoritative sim = Kameo actor cluster           | Accepted (post-greybox) |
| 004 | Persistence = Postgres via sqlx                   | Accepted, **deferred**  |
| 005 | Transport crates: Bevy + Tonic                    | Accepted (stubs exist)  |

## Ceilings (`ponytail:`)

- **Single `World` actor** (ADR-001). Upgrade path: zone-based sharding, each
  zone an independent `World`.
- **No persistence** (ADR-004 deferred). World resets on restart;
  snapshot/append the command log to Postgres later; `step` does not change.
- **No client prediction.** Add only for cosmetic movement.
- **Events rebuild projection client-side.** `Moved`/`Damage`/`TurnEnded`/
  `Stepped` are applied; `SpellCast`/`StatusApplied`/`Rejected` are received but
  not yet visually rendered. Add full effect rendering when the UI needs it.
- **`broadcast::channel(256)`** wired — `Apply` emits events, `Watch` streams
  them. The greyboxing ceiling from the previous revision is resolved.
