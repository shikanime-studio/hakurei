# Free 2D Touhou Asset Sources

Reference for sourcing sprites and VFX for the Hakurei client. Touhou
character art is copyrighted (ZUN fan-use policy: non-commercial fan works
only), so the repo vendors only openly licensed assets and original drawings.

## Vendored assets

Everything is original or openly licensed. Nothing comes from the games, their
music, or other fan artists.

- `hakurei-app/assets/figures/*.svg`: original fan drawings of the characters,
  made for this project (characters © ZUN / Team Shanghai Alice, used under the
  fan-work guidelines below). The SVGs are what the client loads.
- `hakurei-app/assets/backdrops/*.svg`: original views of the zones and the
  title screen, made for this project.
- `hakurei-app/assets/fonts/ShipporiMincho-SemiBold.ttf`: Shippori Mincho
  (<https://github.com/fontdasu/ShipporiMincho>), **SIL OFL 1.1**.
- `hakurei-app/assets/fonts/ZenKakuGothicNew-*.ttf`: Zen Kaku Gothic New
  (<https://github.com/googlefonts/zen-kakugothic>), **SIL OFL 1.1**.

The font files hold Latin, kana, common symbols and only the kanji the client
shows. To add kanji, cut the full font from Google Fonts again with
`pyftsubset --unicodes=... --text=... --layout-features='*'`.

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

- **Touhou fan-work guidelines** (<https://touhou-project.news/guideline/>):
  say clearly that the game is a fan work, which the title and sign-in screens
  do; take nothing out of the official games; don't use other fans' work without
  their permission; don't look like an official title, so no copy of its logo.
- **CC0:** no restriction, no attribution required (credited anyway above).
- **CC-BY:** attribution required — record it here.

## Adding art

Art is compiled into the client by `hakurei-app/src/art.rs`, so an installed
client needs no asset directory.

1. Draw it, or find a CC0 asset. `art-direction.md` describes the style.
2. Record the source and license in this file before importing.
3. Add the SVG under `hakurei-app/assets/` and its name to `art.rs`. A class
   without a figure is drawn as a disc in its side's colour.
