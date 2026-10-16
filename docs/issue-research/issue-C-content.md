## Goal

Broaden the roster and scenarios using the existing kit/scenario framework, with
balance held honest by the 4-archetype population-playtest gate.

## Why now

- Currently 3 classes (Reimu/Marisa/Cirno) and 3 scenarios
  (`skirmish`/`misty_lake`/`scarlet_devil_mansion`).
- `lore.md` lists many more youkai/factions; the class + `Scenario` registry is
  extensible but unused beyond the initial set.
- `hakurei-core/tests/population_playtest.rs` (added PR #71) now gives a
  reproducible balance benchmark — new content must not reintroduce the
  Mountain-dominance defect fixed in PR #70.

## Proposed approach

1. Add 3+ classes in `hakurei-core/src/world/character.rs` (spellcard sets
   within AP/MP budgets; faction membership) — extend the `characters.rs` budget
   test.
2. Add a 4th `Scenario` in `hakurei-core/src/world/scenario.rs` (seed-validated
   per `scenario.rs` unit tests).
3. Re-run `population_playtest` after each addition; assert no faction exceeds
   ~60% win rate across Rusher/Turtle/Generalist/Casual.
4. Keep art as greybox primitives (ADR-002 reskin layer; production assets out
   of engineering scope).

## References

- `docs/design/characters.md` (class + faction spec)
- `docs/design/lore.md` (future-class candidates)
- `hakurei-core/tests/population_playtest.rs` (balance gate, PR #71)
- PR #70 (balance pass), `docs/design/roadmap.md` Phase 4.7 (scenarios)

## Acceptance

New classes/scenario seed-valid and mergeable; population-playtest stays green
with balanced faction win rates. No sim determinism regression.
