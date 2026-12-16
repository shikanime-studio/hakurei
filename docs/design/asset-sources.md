# Free 2D Touhou Asset Sources

Reference for sourcing sprites and VFX for the Hakurei client. Touhou
character art is copyrighted (ZUN fan-use policy: non-commercial fan works
only), so the repo vendors only CC0 assets and **falls back to
faction-coloured primitives automatically** when a file is absent.

## Vendored assets

- `hakurei-app/assets/tile_forest.png` — flat 2:1 isometric forest/grass
  tile (128x64), drawn scaled to 64x32 per board cell by the gpui battle
  view. Source: OpenGameArt "300 Isometric Overworld Tiles" pack
  (<https://opengameart.org/content/300-isometric-overworld-tiles>), file
  `overworld_-_forest_-_flat_128x64.png`, license **CC0 1.0**
  (<https://creativecommons.org/publicdomain/zero/1.0/>).

## Sources

- **OpenGameArt** (opengameart.org) CC0 / CC-BY. Good generic isometric
  tiles, danmaku bullet/particle VFX. Prefer CC0; CC-BY needs attribution.
- **Kenney.nl** (kenney.nl/assets) CC0 isometric packs (tiles, blocks,
  landscape). Cleanest license; download zips from each asset page.
- **itch.io game assets** (itch.io/game-assets/free) Varies per pack —
  check the listed license.
- **The Spriters Resource / Touhou Patch Center** — Touhou sprite rips.
  Per-sheet licenses, typically non-commercial only; verify before import.
- **Touhou Danmaku Kagura** — proprietary; not legally reusable.

## Licensing guidance

- **ZUN's fan-use policy:** Touhou Project is freeware for non-commercial
  fan works; commercial use requires explicit permission from ZUN.
- **CC0:** no restriction, no attribution required (credited anyway above).
- **CC-BY:** attribution required — record it here.

## Drop-in convention

The gpui battle view loads `hakurei-app/assets/tile_forest.png` at runtime
and keeps a flat-colour tile when the file is missing. To add art:

1. Find a CC0 asset (or ZUN-permitted art for non-commercial use).
2. Record the exact URL + license in this file before importing.
3. Drop the PNG under `hakurei-app/assets/` and reference it from the
   relevant view — the fallback keeps the client working without it.

## Ceiling (`ponytail:`)

Only the CC0 board tile is vendored; entities are still coloured discs with
HP labels. Swap in real character sprites (ZUN-permitted) when visual
fidelity matters — the fallback path is already wired.
