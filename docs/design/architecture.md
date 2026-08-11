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

- `hakurei-core` — domain + actors. `world/` is the combat sim (ADR-002/003):
  pure `step` seam, `ai` policy, and the Kameo `WorldActor`. `presence`
  (Phoenix-style online tracking) remains a separate layered concern.
- `hakurei-server` — Tonic gRPC server (ADR-005). `WorldService` wraps the
  combat `WorldActor`; a background driver plays AI factions.
- `hakurei-app` — Bevy thin client (ADR-005). Read-only projection over `Watch`
  deltas; mouse/keyboard commands via `Apply`.

## 3. The `step` seam (the only testable invariant)

From issue #2, verbatim contract:

> `step(state, command) -> (state, Vec<Event>)`: pure data + a contract that is
> deterministic (same input -> same output). No behavior beyond threading state
> through.

- Illegal command returns **unchanged state + `Event::Rejected`**.
- Same `(seed, command)` always yields identical `(state, events)` — the ADR-002
  invariant from issue #1.

This seam is exercised in-process; no server required (see
`docs/agents/netcode.md`). The seam now also feeds the AI: `ai::decide` is a
pure policy over the same `World` type, so enemy behaviour is unit-testable
without a server.

## 4. Seam reconciliation (key)

The original gap is closed: `hakurei-core/src/world/` implements the combat sim,
`hakurei-server` wraps the `WorldActor`, and `hakurei-app` renders it. Presence
stays as a separate concern layered on top (online tracking), not the combat
sim. See `data-model.md` §9 for the mirrored proto types.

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
  (Bevy input → outgoing commands).
- The player controls every entity whose faction is not Youkai Mountain; the
  server-side AI (`ai::decide`) drives Mountain entities (netcode.md).
- Mouse hover highlights reachable cells / spell range; left-click moves along a
  BFS path or casts the selected spellcard; the spellbook bar or `1/2/3` select
  a spellcard, `Esc`/`0`/right-click deselects.
- The camera pans (WASD/arrows), zooms toward the cursor (wheel), and can
  follow the active unit (`F`); the iso projection is world-origin and the
  camera transform owns screen placement.
- The UI is screen-space Bevy UI: turn banner + order strip, unit panel with
  HP/AP/MP bars, spellbook buttons, End Turn button, hint line, and a winner
  overlay. Clicks over UI nodes are gated so they never reach the board.
- Entity sprites are spawned/despawned/moved to match the projection each frame;
  faction-coloured squares on a 10×10 tile grid, optionally replaced by
  `hakurei-app/assets/sprites/*.png` (loaded with a coloured fallback).
- No client prediction yet; spell resolution stays server-authoritative
  regardless (netcode.md ceiling).

## 7. ADR cross-reference

- **ADR-001:** Single authoritative world sim, no sharding — Accepted.
- **ADR-002:** Dofus as mechanical baseline (reskin, not invent) — Accepted.
- **ADR-003:** Authoritative sim = Kameo actor cluster — Accepted
  (post-greybox).
- **ADR-004:** Persistence = Postgres via sqlx — Accepted, **deferred**.
- **ADR-005:** Transport crates: Bevy + Tonic — Accepted (stubs exist).

## Ceilings (`ponytail:`)

- **Single `World` actor** (ADR-001). Upgrade path: zone-based sharding, each
  zone an independent `World`.
- **No persistence** (ADR-004 deferred). World resets on restart;
  snapshot/append the command log to Postgres later; `step` does not change.
- **No client prediction.** Add only for cosmetic movement.
- **Events rebuild projection client-side.** `Moved`/`Damage`/`TurnEnded`/
  `Stepped` are applied; `SpellCast` renders an expanding VFX ring on the target
  cell, `StatusApplied::Frozen` tints the entity blue, and `Rejected` flashes
  the active entity red.
- **`broadcast::channel(256)`** wired — `Apply` emits events, `Watch` streams
  them. The greyboxing ceiling from the previous revision is resolved.
