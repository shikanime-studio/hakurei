## Problem

The grid has no obstacles and no line-of-sight. Spells are point/radius/ cross
only; there are no linear/diagonal line spells and no LOS blocking. Dofus
positioning depends heavily on LOS and line mechanics (Loscap, line pushes).
Hakurei cannot model cover or line plays.

## Acceptance

- [ ] Grid supports obstacle cells that block movement and LOS.
- [ ] LOS raycast util added; linear/diagonal `AoeShape` variants added.
- [ ] Spell application blocked by obstacle along LOS/line.
- [ ] In-process test: obstacle blocks LOS; line spell hits only unobstructed
      cells.
- [ ] `cargo test -p hakurei-core` green.

## References

- Gap analysis: LOS + line mechanics is an A-layer gap.
- `hakurei-core/src/world/grid.rs` `AoeShape`, `aoe_cells`.
