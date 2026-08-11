# Free 2D Touhou Asset Sources

Reference for sourcing sprites and VFX for the Hakurei client. No art is
committed to the repo — the client renders faction-coloured primitives and
**falls back to them automatically** if the sprite PNGs are absent.

## Sources

- **The Spriters Resource** (spriters-resource.com) Per-sheet (check each).
  TH06/07/08 sprite rips; verify license per sheet before importing.
- **Touhou Patch Center** (thpatch.org) THpatch permissive. Fan translations,
  some sprite extracts.
- **OpenGameArt** (opengameart.org) CC0 / CC-BY. Search 'touhou'; limited Touhou
  content but good generic danmaku bullet/particle VFX.
- **itch.io game assets** (itch.io/game-assets/free/tag-touhou) Varies per pack.
  Fan-made asset packs tagged 'touhou' under CC0 or CC-BY.
- **Touhou Danmaku Kagura** (mobile game) Proprietary. Referenced in lore.md;
  not legally reusable.

## Licensing guidance

- **ZUN's fan-use policy:** Touhou Project is freeware for non-commercial fan
  works. Commercial use requires explicit permission from ZUN (Team Shanghai
  Alice). See thpatch.org/wiki/ for community-maintained guidance.
- **Spriters Resource:** Individual sheets carry varying licenses (typically
  personal/non-commercial use). Check each sheet's page before importing.
- **OGA:** Use CC0 assets without restriction; CC-BY requires attribution.
- **itch.io:** Check each pack's listed license before use.

## Drop-in convention

The client already loads `hakurei-app/assets/sprites/{reimu,marisa,cirno}.png`
via Bevy `AssetServer` (class 0/1/2) and keeps the coloured fallback until each
file is present and decoded. To add art:

1. Find a CC0 or ZUN-permitted sprite sheet (or draw one).
2. Record the exact URL + license in this file before importing.
3. Drop the PNGs at `hakurei-app/assets/sprites/` — no code change needed.

## Ceiling (`ponytail:`)

No sprites committed; greybox primitives carry the look. Add real art when the
sim gameplay loop is locked and visual fidelity matters — the drop-in path is
already wired.
