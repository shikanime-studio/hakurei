# ADR-0013: Keep the battle simulation a pure function

Status: Proposed

Date: 2026-12-27

## Context

`hakurei-core` resolves every battle with a hand-written function,
`step(world, command) -> (World, Vec<Event>)`. Rewriting it as a headless Bevy
app has come up before (issue #274), and nothing recorded why it was not done.

Measured on 2026-12-27, on commit e7629fc:

- `hakurei-core/src/world/sim.rs` has 1,372 lines and the whole crate 4,067,
  tests in `src` included. `serde` is its only dependency.
- The four built-in scenarios hold 4 entities each, on boards from 10x10 to
  14x12.
- All 121 tests of the crate, the balance gate among them, run in under one
  second in a debug build. The balance gate takes 0.34 seconds of that.

The balance gate, the playtest panels, the replay tests and the restore of a
saved battle all call `step` and rely on it: the same world and the same
commands always give the same result.

## Decision

Keep the pure core. The simulation does not become a Bevy app, headless or not,
and does not depend on an ECS.

An ECS pays off when thousands of entities can be updated in parallel. A battle
here has a handful, and its rules are strictly sequential. Bevy would also put a
scheduler and a mutable world between a command and its result, so the
determinism that `step` gives for free would have to be enforced by hand.

Bevy is not used anywhere else either. The client draws with gpui (ADR-0008),
and only reads battle state that the server sends. Actors, networking and
storage stay in `hakurei-server`, outside the simulation (ADR-0010).

## When to reopen

- Battles regularly hold more than 100 entities, or `step` takes more than a
  millisecond at the size in play.
- A rule needs continuous time or physics instead of turns.
- Several battles must share one live world state, so that a battle can no
  longer be stepped on its own.

## Consequences

- Rules are tested by calling a function, without a server, a clock or a window.
- New mechanics are written by hand in `sim.rs`. When that file gets hard to
  follow, split it into modules. That is not a reason to change engines.
