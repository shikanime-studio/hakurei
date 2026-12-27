# ADR-0010: One world actor per battle

Status: Accepted, recorded retroactively; implemented

Date: 2026-12-27 (decided earlier, in issue #84)

## Context

ADR-001 and ADR-003 give the whole game one authoritative actor. Every command
queues behind every other, so two battles would slow each other down, and all
players share one board. `docs/design/scalability.md` names this as the first
limit to break (step S1).

## Decision

Each battle gets its own `BattleActor`, found by id through `Battles`.
`SelectCharacter` starts the battle and returns a `battle_id`, and every
`BattleService` request carries that id. The overworld stays outside the
simulation. "Single universe" in ADR-001 now means one shared overworld and one
set of accounts, not one combat board.

The actor owns the complete state of its battle, plays the server's side, and
saves each command to the battle's own row before it answers.

## Consequences

- Battles are isolated and stay deterministic on their own.
- There is no shared boot battle any more, and a request without a battle id is
  refused.
- A battle can move between servers, because its row is complete. The `revision`
  column stops two servers from overwriting each other, but nothing yet decides
  which server should own a battle (issue #275). Run one replica until then.
- Every accepted command waits for one database transaction.
