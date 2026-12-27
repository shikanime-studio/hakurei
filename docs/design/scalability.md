# Scalability Assessment (Phase 5 planning)

> Where the architecture bends and where it breaks as player count, world size,
> and content grow. Grounded in ADR-001/003/004/0007 and the current
> implementation. Companion to `world-map.md` (#78) and the roadmap Phase 5.

## Load model today

One server process runs many battles, each in its own actor (ADR-0010). Every
accepted command is one short Postgres transaction, and every subscriber then
gets a full snapshot (ADR-0007). Any server can load any battle from its row.

## Constraint ladder (in order of first failure)

### 1. One owner per battle — breaks with a second server

Two servers can load the same battle. Revisions stop them from overwriting each
other, but players connected to different servers do not see each other's
commands. **Fix direction:** give each battle one owning server and forward
requests to it (issue #275). Until then, run one replica.

### 2. Full-snapshot fan-out — breaks ~50–100 watchers per battle

Every event re-sends every entity to every subscriber (O(events × entities ×
watchers)). Fine for 4–6 entities; hostile above that, and fatal for an
overworld presence channel. **Fix direction:** delta encoding for large worlds +
interest management (subscribers only get entities in their zone/battle). The
ADR-0007 "events never cross the wire" rule stays; only the snapshot payload
shrinks.

### 3. In-memory zone positions — break on process restart

Battles and progression are saved. The zone a player stands in is not, and it is
separate on each server. **Fix direction:** one small row per subject.

### 4. Turn-based AI pacing — slows wide encounters

The server waits 600ms before each AI turn by default (`HAKUREI_AI_PACE_MS`), so
an encounter with many enemies has long pauses. The wait holds up only its own
battle. **Fix direction:** keep pacing as a presentation-layer concern in
clients instead of a server delay.

### 5. Single process — breaks on host failure / region scale

One boxed deployment means one blast radius and one geography. **Fix
direction:** horizontal sharding by battle instance (natural once #1 lands);
zones don't shard — they're data. Cross-server presence is a later, separate
problem (ADR needed before building).

## What does NOT need scaling work

- The `step` seam: pure function, no shared state — scales trivially because
  battles isolate it.
- Content pipeline: data-only additions cost nothing at runtime (#77/#81).
- Deterministic tests: unaffected by all of the above by construction.

## Sequenced plan

| Step | Change                                       | Unblocks                 | State |
| ---- | -------------------------------------------- | ------------------------ | ----- |
| S1   | One actor per battle                         | concurrent battles (2→N) | Done  |
| S2   | Overworld presence service (no sim)          | hubs/social              | Open  |
| S3   | Delta snapshots for big battles              | 100+ watcher raids       | Open  |
| S4   | One saved row per battle                     | restarts, progression    | Done  |
| S5   | AI decisions inside the battle actor         | wide PvE                 | Done  |
| S6   | One owning server per battle, many processes | regions, HA              | Open  |

## Honest limits of this assessment

Numbers are order-of-magnitude reasoning from the architecture, not load-test
results — no benchmark suite exists yet. Before trusting any threshold, add a
headless soak: N bots × M battles through the gRPC surface measuring p99 turn
latency (the playtest harness population runner is the natural seed for it, once
the Windows live-harness timing race is fixed).
