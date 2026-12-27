# Free 2D Touhou Asset Sources

Reference for sourcing sprites and VFX for the Hakurei client. Touhou
character art is copyrighted (ZUN fan-use policy: non-commercial fan works
only), so the repo vendors only CC0 assets and original drawings.

## Vendored assets

- `hakurei-app/assets/tile_forest_{0,1,2}.png`: 2:1 isometric forest tiles
  (128x64), cut from the sheet `overworld_-_forest_-_flat_128x64.png` and masked
  to the diamond. Source: OpenGameArt "300 Isometric Overworld Tiles" pack
  (<https://opengameart.org/content/300-isometric-overworld-tiles>), license
  **CC0 1.0** (<https://creativecommons.org/publicdomain/zero/1.0/>).
- `hakurei-app/assets/sprites/*.svg`: original fan drawings of Reimu, Marisa,
  Cirno and Remilia made for this project (characters © ZUN / Team Shanghai
  Alice, used under the fan-use policy below). The `.png` files next to them are
  2x renders, and are what the client loads.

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

## Adding art

Art is compiled into the client by `hakurei-app/src/art.rs`, so an installed
client needs no asset directory.

1. Find a CC0 asset (or ZUN-permitted art for non-commercial use).
2. Record the exact URL and license in this file before importing.
3. Add the PNG under `hakurei-app/assets/` and to `art.rs`. A class without a
   figure is drawn as a disc in its side's colour.
