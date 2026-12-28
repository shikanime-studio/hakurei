# Art Direction

How Hakurei looks and feels. The code is in `hakurei-app/src/theme.rs` (colours,
type, buttons, cards), `art.rs` (figures and backdrops) and `danmaku.rs`.

## Idea

Gensokyo is quiet, and danmaku is loud. Screens are night, paper and ink, so
that the only bright, moving things are the bullets and what the player should
look at.

## Rules

- **Night and paper.** The world sits on a deep indigo night. Anything to read
  or choose is a sheet of paper with ink on it.
- **Vermilion is for acting.** One vermilion button per screen: the main action.
- **Gold is for now.** It marks whose turn it is and what is selected.
- **Serif for names, sans serif for reading.** Shippori Mincho sets titles, names
  and spell cards. Zen Kaku Gothic New sets everything else. A kanji may
  decorate, but never carries meaning that is not also in English.
- **Every zone has its own view and ground**, tied to its incident: scarlet dusk
  at the mansion, pale cherry and snow in the Netherworld.
- **Flat shapes, one ink outline, one shade.** Figures are chibi, 3:4, with the
  feet at the bottom centre. Backdrops have no outline, so figures stand out.
  Bands of mist, as on painted screens, tie the backdrops together.

## Dialogue

Whoever speaks stands beside a sheet of paper with what they say. Narration has
no figure. The quest line on top of the world is night with the chapter in gold.

## World map

- **The land is dusk, the people are not.** `zone_art.rs` dims every colour of
  the land towards the night, so that figures and names stand out.
- **Gold is the player, a red ring starts a duel.** Nothing else on the land uses
  either as a mark.
- **Every region has its own plants**: pines and mushrooms in the Forest of
  Magic, autumn trees on Youkai Mountain, cherries in the Netherworld, bare trees
  at Muenzuka. Near a border both regions' plants mix and the ground changes
  little by little, so that no line shows.
- **Roads are lit.** Stone lanterns stand beside them, only on cells where nobody
  can walk.
- **Other players are travellers** in a straw hat and a robe of their own colour,
  so that nobody is taken for a character of the story.
- `scenery.rs` draws plants, rocks and lanterns as pictures, once for each region.
  A picture paints much faster than the shapes it is made of.

## Danmaku

A caster is known by the shape of the bullets first and their colour second, so
colour is never the only cue.

| Caster  | Shape  | Colour     |
| ------- | ------ | ---------- |
| Reimu   | Amulet | Red        |
| Marisa  | Star   | Yellow     |
| Cirno   | Shard  | Ice blue   |
| Remilia | Bat    | Crimson    |
| Meiling | Drop   | Orange     |
| Youmu   | Blade  | Green      |
| Yuyuko  | Butterfly | Pink    |
| Others  | Orb    | Violet     |

A cast declares its card by name, sends bullets from the caster to the cells it
hits, and bursts there with the damage. It takes about a second and never blocks
input. An announced card shows its name at once and its bullets when it goes off.
Until then its cells carry the same mark for every caster and in every zone:
magenta, hatched and outlined, with the damage. Nothing else is magenta.

## Fan work

The title and sign-in screens say that the game is an unofficial fan work.
`asset-sources.md` lists the rules and the source of every asset.
