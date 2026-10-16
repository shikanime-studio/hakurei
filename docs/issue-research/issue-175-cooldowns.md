## Problem

Spellcards are gated only by AP cost. There is no per-spell cooldown or leveled
variant selection, so the same spell is spammed every turn (see #169 — scripted
brain casts card#0 3×/turn) and kits cannot branch. Dofus spells have recharge
timers and level choices.

## Acceptance

- [ ] `Spellcard` gains a `cooldown` field; per-entity cooldown tracker in
      `World`/`Entity`.
- [ ] Cast is rejected while on cooldown; cooldown decrements each turn.
- [ ] Leveled variant selection hook present (at least data model).
- [ ] In-process test: cast sets cooldown, blocks recast until expired, then
      allowsy.
- [ ] `cargo test -p hakurei-core` green.

## References

- Gap analysis: spell variants + cooldowns is an A-layer gap.
- Related: #169 (rote casting) — cooldowns constrain spam.
- `hakurei-core/src/world/character.rs` `Spellcard`.
