## Problem

hakurei has no summon/invocation system. Dofus classes are defined by their
summons (Osamodas, Enutrof, etc.). Every combatant is a seeded scenario entity;
there is no owned, temporary, TTL-bounded entity the player can field.

## Acceptance

- [ ] A spawn mechanism creates an owned temporary entity (summon) with a turn
      limit / TTL.
- [ ] Summon enters `turn_order`, acts on owner's initiative, despawns on expiry
      or owner death.
- [ ] In-process test: summon spawned, takes a turn, despawns after TTL; owner
      death removes summons.
- [ ] `cargo test -p hakurei-core` green.

## References

- Gap analysis: summons is a blocking A-layer gap.
- `hakurei-core/src/world/types.rs` `World::spawn_entity`; `turn_order`.
