# Isometric View

The tactical grid is a 2D integer lattice `(gx, gy)` where the server-side sim
(ADR-002) uses Chebyshev distance. The gpui client (ADR-0008) draws it with the
projection below: tile and character images, with highlights painted as diamonds
between them. `hakurei-app/src/board.rs` holds the maths.

## Coordinate transform (grid → world)

```text
world_x = (gx - gy) * TILE_W / 2
world_y = (gx + gy) * TILE_H / 2
```

`TILE_W = 2 * TILE_H` (2:1 isometric ratio). `Board::fit` picks the largest tile
up to 96 px that fits the window. Board pixels add an offset so that the
leftmost cell starts at 0. There is no camera: the whole board is always in view.

## Inverse transform (world → grid)

For mouse targeting (`Board::cell_at`), with `(0, 0)` at the top corner of cell
`(0, 0)`:

```text
u = px / (TILE_W / 2)
v = py / (TILE_H / 2)
gx = floor((v + u) / 2)
gy = floor((v - u) / 2)
```

The view must use this and not the bounding boxes of the tiles, which overlap
their neighbours at every corner.

## Why isometric

- Dofus (ADR-002 baseline) uses an isometric tactical grid. Matching the visual
  style keeps the reskin coherent.
- Chebyshev distance (diagonal = 1) maps to a diamond-shaped reachability
  pattern on screen, which reads intuitively for range/AoE feedback.

## Logical vs visual

Range, AoE, and movement validation all operate on the integer grid
(`hakurei-core/src/world/grid.rs`). Only the visual projection is isometric; the
sim layer is projection-agnostic.

## Ceiling (`ponytail:`)

This is a fixed 2:1 dimetric projection. If true perspective or terrain
elevation is needed later, extend the transform with a Z component.
