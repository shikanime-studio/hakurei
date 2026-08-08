# Isometric View

The tactical grid is a 2D integer lattice `(gx, gy)` where the server-side sim
(ADR-002) uses Chebyshev distance. The Bevy client renders it isometrically.

## Coordinate transform (grid → screen)

```text
screen_x = (gx - gy) * TILE_W / 2 + offset_x
screen_y = (gx + gy) * TILE_H / 2 + offset_y
```

Where `TILE_W = 64`, `TILE_H = 32` (2:1 isometric ratio), `offset_x` centers the
grid horizontally in the window, and `offset_y` is a small top margin.

For a 10×10 grid in a 640×640 window:

- Grid spans `(0..9, 0..9)` → screen x range: `(-9..9) * 32 = -288..288`,
  centered with `offset_x = 320`.
- Screen y range: `(0..18) * 16 = 0..288`, with `offset_y = 120`.

## Inverse transform (screen → grid)

For mouse-click targeting (future work):

```text
# tw = TILE_W/2, th = TILE_H/2
gx = round((sx - ox) / tw + (sy - oy) / th) / 2
gy = round((sy - oy) / th - (sx - ox) / tw) / 2
```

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
