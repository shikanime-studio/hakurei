## Problem

Movement is voluntary only — units walk; nothing pushes, pulls, or displaces,
and the board is inert (no glyphs, traps, portals, poison tiles). In Dofus,
fights are won by _shoving_ enemies off ledges and onto stateful cells.
Hakurei's `Coord` grid has no cell state and no displacement command.

## Acceptance

- [ ] Grid cells carry optional state (glyph / trap / portal / poison) affecting
      entities that enter.
- [ ] A displacement mechanism (Push/Pull effect or command) moves a target
      along a vector, blocked by bounds/obstacles.
- [ ] In-process test: push moves target N cells and is blocked by map edge;
      glyph applies status on cell entry.
- [ ] `cargo test -p hakurei-core` green.

## References

- Gap analysis: push/pull + state cells is a blocking A-layer gap.
- `hakurei-core/src/world/grid.rs` (`Coord`, `aoe_cells`).
