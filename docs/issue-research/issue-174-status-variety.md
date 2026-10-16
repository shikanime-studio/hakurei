## Problem

`StatusKind` currently defines only `Frozen`. Dofus tactics rely on a rich
status vocabulary (haste, blind, silence, silence, regen, armor-break, mark)
that creates the decision space. Hakurei cannot express most control/utility
effects.

## Acceptance

- [ ] `StatusKind` extended with Haste / Blind / Silence / Regen / ArmorBreak /
      Mark (minimum viable set).
- [ ] Each status has apply/decay/turn-effect logic in `sim.rs`; Freeze
      unchanged in behavior.
- [ ] In-process tests: each new status applies, decays, and produces its
      effect.
- [ ] `cargo test -p hakurei-core` green.

## References

- Gap analysis: status variety is an A-layer gap.
- `hakurei-core/src/world/types.rs` `StatusKind`;
  `hakurei-core/src/world/sim.rs` freeze handling.
