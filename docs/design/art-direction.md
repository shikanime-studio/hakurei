# Art Direction

How Hakurei looks and feels. The code is in `hakurei-app/src/theme.rs` (colours,
type, buttons, cards), `people.rs`, `plants.rs`, `buildings.rs`, `zone_art.rs`,
`ground.rs` and `relief.rs` (the land) and `danmaku.rs`.

## Idea

Gensokyo is quiet, and danmaku is loud. Screens are night, paper and ink, so
that the only bright, moving things are the bullets and what the player should
look at.

## Rules

- **Night and paper.** The world sits on a deep indigo night. Anything to read
  or choose is a sheet of paper with ink on it.
- **Vermilion is for acting.** One vermilion button per screen: the main action.
- **Gold is for now.** It marks whose turn it is and what is selected.
- **Serif for names, sans serif for reading.** Shippori Mincho sets titles,
  names and spell cards. Zen Kaku Gothic New sets everything else. A kanji may
  decorate, but never carries meaning that is not also in English.
- **Every zone has its own view and ground**, tied to its incident: scarlet dusk
  at the mansion, pale cherry and snow in the Netherworld.
- **Grown, not cute.** People have natural proportions, about six heads tall, with
  small faces. Colours are those of cloth and leaves outdoors, never pure.
- **Nothing is even.** Trees, rocks and the ends of roads are irregular, and no
  two next to each other look the same.
- **The land is behind every screen**, slowly swaying (`zone_art::vista`). A shade
  over it keeps the text readable.

## One scale

A person is about 48 map units tall, or 50 with their hair. Everything has the size
that it needs beside them:

| What | Height in map units |
|---|---|
| Door of a hall | 52 |
| Wall of a hall, of the mansion | 66, 56 |
| Hall, the shrine | 90 to 112, 145 |
| Torii | 125 |
| Broad tree, pine, bamboo | 95 to 115, 105 to 140, 110 to 155 |
| Cherry tree of the netherworld | 190 |
| Stone lantern, sign, memorial stone | 60, 42, 47 |
| Donation box | 18 |

What stands in front of the player, or of a place near them, is see-through. No tall
tree grows right in front of a place.

## A painted, lit scene

The land and the duels look like a small painted stage in soft light, sharp in
the middle and out of focus near and far. No art, layout or effect is taken from
another game.

- **Nobody sees the cells.** The rules need squares, but the land does not show
  them. Shores, banks and roads wander, roofs hang and rise at their corners, and
  marks on the ground are round. Only a duel shows its cells, as thin lines.
- **No pixels.** Pictures have two pixels for each map unit and smooth edges.
  People, plants, buildings and landmarks are renders of our own 3D models.
- **2.5D, without a 3D engine.** The models are rendered ahead of time, with
  how each pixel turns beside its colour. The client draws only pictures, so the
  camera can't turn, and light changes in simple ways.
- **The ground is one surface.** `ground.rs` paints it in pieces away from the
  thread that draws, and keeps the pieces that are near.
- **People turn.** Each has eight sides and a walk. They look where they walk, at
  the target of their card, and at a player who comes near.
- **The light comes from the upper left.** Its side gets a bright rim, the other
  side a dark one. Everything throws a shadow of its own shape to the lower
  right (`diorama::cast`), and hills shade what lies behind them.
- **The land has heights.** `relief.rs` raises hills, plateaus and cliffs, the
  same in every client. The rules know only flat cells, so height never changes
  a walk or a duel. Water, buildings and the ground of a duel lie even. No slope
  hides the land behind it, so a click always finds its cell. A new thing in the
  land gets its place from `View::stand`, or it floats.
- **Every region has its own light, shade and motes** (`diorama::mood`): a low
  sun and petals at the shrine, green light and fireflies in the Forest of
  Magic.
- **What is far or very near is blurred.** What stands near the upper and lower
  edge of the window is out of focus. Mist lies between the rows of the land and
  adds up with the distance. Leaves right before the camera pass faster than the
  land, and only along the edges, where they hide nothing.
- **Water shows what stands beside it.** `ground.rs` leaves the water partly
  clear, and `Pen::reflections` paints under it.
- **Lanterns light what stands near them**, from their own side. Buildings know
  their real shape (`diorama::lit_by_shape`). For people and plants it is guessed
  from their outline (`diorama::lit`).
- **A duel is fought where it is met**, on ground that is cleared for it.
- gpui has no shaders. Blurred, lit and mirrored pictures are made once and
  kept, and light is a picture over the others.

## Dialogue

Whoever speaks stands beside a sheet of paper with what they say. Narration has
no figure.

## Interface

- **Night for what stays, paper for what is read.** Frames, bars and windows are
  night, so that the land stays the brightest thing. Cards, dialogue and
  information that comes and goes are paper.
- **The middle is free.** The player is at the top left, the map and the story
  goal at the top right, the menu bar at the bottom centre. Chat has the bottom
  left, and a group stands under the player.
- **Every button that is used often has a key**, written beside it
  (`theme::keycap`).
- **A window never stops the world.** `windows.rs` holds the windows and the bar
  that opens them, and says how to add one.
- **Nothing is hidden in a duel.** Pointing at anybody shows their health and
  cards, and an aimed card shows what it will do to whom, friends included.
- **A player is a chosen name**, never the subject of their sign-in.

## World map

- **The land is dim, the people are not.** `zone_art.rs` dims every colour of
  the land towards the night, so that figures and names stand out.
- **Gold is the player, a red ring starts a duel.** Nothing else on the land
  uses either as a mark.
- **Every region has its own plants**: pines and mushrooms in the Forest of
  Magic, autumn trees on Youkai Mountain, cherries in the Netherworld, bare trees
  at Muenzuka. Near a border both regions' plants mix and the ground changes
  little by little, so that no line shows.
- **Roads are lit.** Stone lanterns stand beside them, only on cells where nobody
  can walk.
- **Other players are travellers** in a straw hat and a robe of their own colour,
  so that nobody is taken for a character of the story.
- `plants.rs` gives the plants, rocks and grass the colours of each region.
  `buildings.rs` does the same for buildings and landmarks. `scenery.rs` draws
  the mushrooms.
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
| Momiji  | Blade  | Grey       |
| Nitori  | Drop   | Blue       |
| Yuugi   | Orb    | Orange     |
| Parsee  | Petal  | Green      |
| Komachi | Orb    | Gold       |
| Mokou   | Flame  | Fire red   |
| Reisen  | Round  | Rose       |
| Tewi    | Clover | Leaf green |
| Kaguya  | Jewel  | Lilac      |
| Eirin   | Arrow  | Blue       |
| Others  | Orb    | Violet     |

Bullets are lights: each has a halo, and a hit lights up its cell.

A cast declares its card by name, sends bullets from the caster to the cells it
hits, and bursts there with the damage. It takes about a second and never blocks
input. An announced card shows its name at once and its bullets when it goes
off. Until then its cells carry the same mark for every caster and in every
zone: magenta, hatched and outlined, with the damage. Nothing else is magenta.

## Fan work

The title and sign-in screens say that the game is an unofficial fan work.
`asset-sources.md` lists the rules and the source of every asset.
