# Free 2D Touhou Asset Sources

Reference for sourcing sprites and VFX for the Hakurei client. Touhou
character art is copyrighted (ZUN fan-use policy: non-commercial fan works
only), so the repo vendors only openly licensed assets and original drawings.

## Vendored assets

Everything is original or openly licensed. Nothing comes from the games, their
music, or other fan artists.

- `hakurei-app/assets/content/people/*.png` and `portraits/*.png`, also those in
  `packs/*`: original pictures of the characters (characters © ZUN / Team
  Shanghai Alice, used under the fan-work guidelines below).
  `hakurei-app/art/people.py` models and renders them.
- `hakurei-app/assets/content/plants/*.png`: original plants and rocks, made by
  `hakurei-app/art/plants.py`. Red is the material and green the tone, and the
  client gives them the colours of a region.
- `hakurei-app/assets/content/buildings/*.png`: original halls, walls and landmarks,
  modelled and rendered by `hakurei-app/art/buildings.py`. Red is the material and
  green the tone. Beside each picture, `*_turn.png` says how it turns: red to the
  right, green up and blue to the viewer.
- `hakurei-app/assets/content/fonts/KaiseiTokumin-ExtraBold.ttf`: Kaisei Tokumin
  (<https://github.com/FontKai/Kaisei-Tokumin>), **SIL OFL 1.1**.
- `hakurei-app/assets/content/fonts/Inter-*.ttf`: Inter
  (<https://github.com/rsms/inter>), **SIL OFL 1.1**, two weights cut from the
  variable font with `fontTools.varLib.instancer` at `opsz=14`.
- `hakurei-app/assets/content/fonts/ZenKakuGothicNew-Regular.ttf`: Zen Kaku Gothic
  New (<https://github.com/googlefonts/zen-kakugothic>), **SIL OFL 1.1**.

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

Art lies in `hakurei-app/assets/content`. The launcher downloads what changed
into the folder `content` beside the game (ADR-0018). So a new version of a
picture reaches players without a new game. `HAKUREI_CONTENT` is another folder.

1. Draw it, or find a CC0 asset. `art-direction.md` describes the style.
2. Record the source and license in this file before importing.
3. For a person, add a function to `hakurei-app/art/people.py`, run it with their
   name (it needs `numpy` and `pillow`). For somebody from a content pack, move the
   pictures to `people` and `portraits` in the pack; from then on the script writes
   them there. A class without a picture is drawn as a
   disc in its side's colour.
4. For a plant, do the same with `plants.py` and `plants.rs`.
5. For a building or a landmark, do the same with `buildings.py` and
   `buildings.rs`. A new shape of a hall or a wall in the land needs a render too,
   and a test says which one is missing.

## Packs that would fit

The client draws flat pictures, seen from an isometric camera on cells twice as
wide as high. So these kinds of packs can help:

- 2D isometric scenery (2:1), painted, not pixel art.
- 3D models of nature, or of a Japanese village or shrine. We would render them
  once from our camera, as `art/` does with our own models.
- 2D sprite sheets of effects, such as hits, smoke and magic circles.

Unreal materials, Niagara effects, landscapes, blueprints and side-view tilesets
do not fit. A pack from a store must not enter this public repository, because its
license forbids handing the files on. Check the license of each one.
