# Scalability Assessment (Phase 5 planning)

> Where the architecture bends and where it breaks as player count, world size,
> and content grow. Grounded in ADR-001/003/004/0007 and the current
> implementation. Companion to `world-map.md` (#78) and the roadmap Phase 5.

## Load model today

Any number of servers run together. Each battle is one actor on one of them
(ADR-0010, ADR-0011), and a server that joins takes over its share of the
battles. Every accepted command is one short Postgres write, and every
subscriber then gets a full snapshot (ADR-0007).

## What a server adds

Measured on 2026-12-27 with release builds on one 4-core machine. Each server
was limited to 0.2 of a core, 200 battles were played as fast as possible, and
Postgres shared two other cores with the load generator. The numbers are the
means of two runs.

| Servers | Commands per second | Median latency |
| ------- | ------------------- | -------------- |
| 1       | 1,144               | 90 ms          |
| 2       | 1,777               | 56 ms          |
| 3       | 2,716               | 25 ms          |
| 4       | 3,188               | 16 ms          |

With a whole core for each server and one core for Postgres, one server reached
3,418 commands per second and two reached 3,924. Postgres was then the limit.

These numbers compare server counts. They are not a player count: everything ran
on one machine without network delay, and real players pause between commands.

## Constraint ladder (in order of first failure)

### 1. One Postgres — breaks at a few thousand commands per second

Every command is a write to one database, and the servers wait for it. **Fix
direction:** a larger database first. Then save several battles of one server in
one write, and only then split battles over several databases, which their
random ids allow.

### 2. Full-snapshot fan-out — breaks ~50–100 watchers per battle

Every event re-sends every entity to every subscriber (O(events × entities ×
watchers)). Fine for 4–6 entities; hostile above that, and fatal for an
overworld presence channel. **Fix direction:** delta encoding for large worlds +
interest management (subscribers only get entities in their zone/battle). The
ADR-0007 "events never cross the wire" rule stays; only the snapshot payload
shrinks.

### 3. Uneven connections — breaks when servers join a busy cluster

Battles move to a new server, but open connections stay where they are. The old
servers keep all the streams and forward them. **Fix direction:** limit how long
a connection lives, so that clients reconnect and spread out.

### 4. Turn-based AI pacing — slows wide encounters

The server waits 600ms before each AI turn by default (`HAKUREI_AI_PACE_MS`), so
an encounter with many enemies has long pauses. The wait holds up only its own
battle. **Fix direction:** keep pacing as a presentation-layer concern in
clients instead of a server delay.

### 5. One region — breaks with players far away

All servers share one database, so they have to be close to it. **Fix
direction:** decide what "one Gensokyo" means across regions before building
anything (ADR needed).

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
| S6   | One owning server per battle, many processes | capacity, HA             | Done  |
| S7   | Grouped saves                                | more commands per second | Open  |

## Honest limits of this assessment

Apart from the table above, thresholds are reasoning from the architecture, not
load-test results. Before trusting any of them, measure with servers on separate
machines, realistic pauses between commands, and many watchers.
