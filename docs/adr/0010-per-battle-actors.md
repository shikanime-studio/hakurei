# ADR-0010: One world actor per battle

Status: Accepted, recorded retroactively; partly implemented

Date: 2026-12-27 (decided earlier, in issue #84)

## Context

ADR-001 and ADR-003 give the whole game one authoritative actor. Every command
queues behind every other, so two battles would slow each other down, and all
players share one board. `docs/design/scalability.md` names this as the first
limit to break (step S1).

## Decision

Each battle gets its own `WorldActor`, tracked by a `BattleRegistry`.
`SelectCharacter` starts the battle and returns a `battle_id`, and every
`BattleService` request carries that id. The overworld stays outside the
simulation. "Single universe" in ADR-001 now means one shared overworld and one
set of accounts, not one combat board.

The change follows expand and contract: add the registry beside the boot actor,
move callers over, then remove the boot actor.

## Consequences

- Battles are isolated and stay deterministic on their own.
- The expand half is merged: the registry, the wire field and the routing. The
  server does not attach the registry, so production still uses the boot actor.
- Before attaching it, a private battle needs its own AI driver and progression
  watcher, correct ownership for the joining player, ids that start at 1, a
  `Subscribe` stream that stays on its own battle, a stable turn order, and
  removal when it ends.
- Registry battles have no checkpoint. Saving them needs a table with one row per
  battle, because `world_checkpoint` holds a single row.
