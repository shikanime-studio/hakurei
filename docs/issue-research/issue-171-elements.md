## Problem

hakurei damage is flat HP subtraction (`SpellEffect::Damage(amount)`). There is
no elemental model (Fire/Water/Earth/Air/Neutral), no per-entity resistances,
and no shield/armor layer. Dofus tactical combat is built on the element
rock-paper-scissors plus shield mechanics; without it, kits cannot differentiate
and positioning/element choice is meaningless.

## Acceptance

- [ ] `Element` enum (Fire/Water/Earth/Air/Neutral) added to `SpellEffect` and
      to `Entity` (resistances + shield pool).
- [ ] `step_spellcard` applies damage modified by target resistance, then shield
      absorption, then HP; neutral ignores resist.
- [ ] In-process test: Fire spell vs Fire-resistant entity deals reduced damage;
      shield absorbs before HP.
- [ ] `cargo test -p hakurei-core` green.

## References

- Prior gap analysis: missing elemental typing + shields is the #1 combat-depth
  gap vs Dofus.
- `hakurei-core/src/world/sim.rs` `step_spellcard` (current flat damage at
  ~L367).
