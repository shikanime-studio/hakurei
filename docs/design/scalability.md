# Scalability Assessment (Phase 5 planning)

> Where the architecture bends and where it breaks as player count, world size,
> and content grow. Grounded in ADR-001/003/004/0007 and the current
> implementation. Companion to `world-map.md` (#78) and the roadmap Phase 5.

## Load model today

One server process = one authoritative `WorldActor` (ADR-001/003). Every
mutation is an actor ask (`Apply`); every subscriber gets full-snapshot pushes
on a coalesced event broadcast (ADR-0007 bridge). Persistence is fire-and-
forget checkpoints (ADR-004).

This is ideal for **one battle at a time**. It is not yet an MMO shape.

## Constraint ladder (in order of first failure)

### 1. Single-actor serialization — breaks ~2 concurrent battles

All commands in Gensokyo funnel through one actor mailbox. Two simultaneous
battles halve each other's turn latency; ten make the game unplayable. **Fix
direction:** battle-scoped actors — one `WorldActor` per instanced encounter
(the zone graph already instances battles), with the overworld living outside
any sim. This is the single highest-leverage change and it is compatible with
determinism: each battle keeps its own deterministic seam.

### 2. Full-snapshot fan-out — breaks ~50–100 watchers per battle

Every event re-sends every entity to every subscriber (O(events × entities ×
watchers)). Fine for 4–6 entities; hostile above that, and fatal for an
overworld presence channel. **Fix direction:** delta encoding for large worlds +
interest management (subscribers only get entities in their zone/battle). The
ADR-0007 "events never cross the wire" rule stays; only the snapshot payload
shrinks.

### 3. In-memory world — breaks on process restart

No checkpoint = total state loss (ADR-004 seam exists but is untested; #73).
**Fix direction:** land #73, then checkpoint per battle instance rather than one
global blob; overworld position becomes a small per-subject row.

### 4. Turn-based AI pacing — breaks under many mobs

The server AI driver sleeps 600ms/turn by default (`HAKUREI_AI_PACE_MS`) and
processes one entity at a time. Wide encounters (3+ mobs) already stress the
live harness on Windows (issue #75-class timing races). **Fix direction:** batch
AI decisions per tick inside the battle actor (pure `ai::decide` is already
side-effect free), keep pacing as a presentation-layer concern in clients
instead of server sleep.

### 5. Single process — breaks on host failure / region scale

One boxed deployment means one blast radius and one geography. **Fix
direction:** horizontal sharding by battle instance behind a gateway (natural
once #1 lands); zones don't shard — they're data. Cross-server presence is a
later, separate problem (ADR needed before building).

## What does NOT need scaling work

- The `step` seam: pure function, no shared state — scales trivially because
  battles isolate it.
- Content pipeline: data-only additions cost nothing at runtime (#77/#81).
- Deterministic tests: unaffected by all of the above by construction.

## Sequenced plan

| Step | Change                                   | Unblocks                    | Effort |
| ---- | ---------------------------------------- | --------------------------- | ------ |
| S1   | Per-battle `WorldActor` instances        | concurrent battles (2→N)    | M      |
| S2   | Overworld presence service (no sim)      | hubs/social                 | M      |
| S3   | Delta snapshots for big battles          | 100+ watcher raids          | M-L    |
| S4   | #73 persistence + per-battle checkpoints | restarts, progression (#79) | M      |
| S5   | Batched AI decisions                     | wide PvE, harness stability | S      |
| S6   | Gateway + multi-process sharding         | regions, HA                 | L      |

S1+S2 are prerequisites for calling anything here an "MMO" in good conscience;
both slot cleanly into #78's open-world slice rather than after it.

## Honest limits of this assessment

Numbers are order-of-magnitude reasoning from the architecture, not load-test
results — no benchmark suite exists yet. Before trusting any threshold, add a
headless soak: N bots × M battles through the gRPC surface measuring p99 turn
latency (the playtest harness population runner is the natural seed for it, once
the Windows live-harness timing race is fixed).
