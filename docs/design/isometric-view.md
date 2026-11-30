# Isometric View

The tactical grid is a 2D integer lattice `(gx, gy)` where the server-side sim
(ADR-002) uses Chebyshev distance. The gpui client (ADR-0008) currently renders
the board as a flat retained-2D cell grid; the isometric projection below is
the design target for a richer renderer.

## Coordinate transform (grid → world)

```text
world_x = (gx - gy) * TILE_W / 2
world_y = (gx + gy) * TILE_H / 2
```

Where `TILE_W = 64`, `TILE_H = 32` (2:1 isometric ratio). The projection is
world-origin: no window offsets. The gpui client does not use this projection
yet — `battle_view.rs` lays cells out row-major as 44 px divs and hit-tests
clicks per cell, so no camera transform is applied. When the isometric
renderer lands, screen positioning is the camera's job: a pan/zoom state
applied to the projection. For a 10×10 grid the world span is x `-288..288`,
y `0..288`, centered on `(0, 144)`.

## Inverse transform (world → grid)

For mouse-click targeting:

```text
# tw = TILE_W/2, th = TILE_H/2
gx = round(world_x / tw + world_y / th) / 2
gy = round(world_y / th - world_x / tw) / 2
```

With an isometric camera, the client would map screen → world (accounting for
pan and zoom) before applying this inverse; the current flat gpui grid skips
the world step and hit-tests cells directly.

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
