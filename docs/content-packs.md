# Content packs

A content pack adds people, duels, places and a chapter of the story to the game,
without a change of the program. It is a folder in `packs/`. `packs/eientei` is a
complete one with everything in it, and the best place to copy from.
[ADR-0020](adr/0020-content-packs.md) has the reasons.

## Try a change

```sh
$EDITOR packs/eientei/story.toml
cargo test -p hakurei-content     # is everything in order?
cargo run -p hakurei-server -- --addr 127.0.0.1:50051
cargo run -p hakurei-app
```

Both programs read the packs when they start. `HAKUREI_PACKS` names another
folder with packs. Without it they look for `content/packs` beside the program,
and then for `packs/` in the repository.

If something is wrong, the server says what and does not start:

```text
Error: "content packs: scenario eientei_moon: entity 2 out of bounds at (31, 5)"
```

To play one duel at once, name it: `HAKUREI_SCENARIO=eientei_moon`.

## What is in the folder

| File                  | What it adds                                             |
| --------------------- | -------------------------------------------------------- |
| `pack.toml`           | `format = 1` and a name. The only file that must be there |
| `characters.toml`     | Cards, and the people who hold them                      |
| `duels.toml`          | Who fights where, and which script they follow           |
| `places.toml`         | People and landmarks in a zone, and ground laid over it  |
| `story.toml`          | One chapter and its steps                                |
| `scripts/*.wasm`      | Scripts, see below                                       |
| `people/NAME.png`     | A small picture for the land and the board               |
| `portraits/NAME.png`  | A large one for the dialogue                             |

The name of the folder is the id of the pack. Packs are read in the order of
their names.

## People and their cards

A `[[card]]` has a `name`, a `cost` in AP and a `range`. The rest is optional:

- `area` is `"single"`, `"cross"`, `{ radius = 2 }` or `{ beam = 8 }`.
- `effect` is `{ damage = 9 }`, `{ drain = 3 }`, `"freeze"`, `{ push = 2 }`,
  `{ pull = 2 }` or `{ glyph = { damage = 3, duration = 2 } }`.
- `rest` is how many of their own turns somebody waits before the next cast.
- `declared = true` marks the cells first, and goes off when the next turn of its
  owner begins.

A `[[character]]` has a `class`, a number that nobody else has and that **never
changes**, because it is saved with battles. 0 to 19 are taken.

- `hand` lists cards of the same file by name. A hand must cost more than `ap`,
  so that nobody casts all of it in one turn.
- `phases` replace the hand once the HP are down to `hp` percent.
- `counter` answers the loss of `after` HP in one round, from level 3 on.
- `figure` is the file name of their pictures. `hakurei-app/art/people.py` draws
  them ([Asset sources](design/asset-sources.md)).
- `bullet` is one of `amulet`, `star`, `shard`, `bat`, `drop`, `blade`,
  `butterfly`, `orb`, `petal`, `flame`, `round`, `clover`, `jewel`, `arrow`.

## Duels

Reimu and Marisa stand on the left of the board; a `[[duel]]` sets its `size` and
the `foes`. A foe is somebody of the same pack, or one of those who come with the
game: Cirno, Remilia, Momiji, Nitori, Yuugi, Parsee and Komachi. Enemies get
stronger with the level of the player by themselves.

`side` is `"mansion"` or `"mountain"` for opponents who belong there, and `party`
puts Reimu and Marisa on two other cells.
`opening` and `ending` are said around the duel when it is not part of a story.

See how hard a new one is. This plays every duel at several levels and prints the
health that is left:

```sh
cargo test -p hakurei-core --test live_pacing -- --nocapture
```

## Places

A `[[place]]` stands in a zone that exists. With a `figure` it is a person, and
without one a landmark. With `duel` anybody can ask for that duel there at any
time. A duel of the story does not need it.

`[[ground]]` is laid over the ground of a zone, with the upper left corner at
`at`. The signs are those of `Terrain` in `hakurei-content/src/zones.rs`, and a
space leaves the cell as it was. Every place needs an `o`, and a way to it.

## The story

A pack has at most one `[chapter]`, which comes `after` another one. That one may
be in any other pack. Only the first chapter of the story has no `after`. The
steps are told in order. A `[[step]]` with `win` is a duel to win at its place, and
`after` is what is said then. Any other step is over once the `lines` were heard.
The rules for writing are in [Story](design/story.md).

**Never rename a step that players have finished.** The server saves its id, and
their story would rest until the id is back.

The fonts of the game hold Latin letters and only a few kanji
([Asset sources](design/asset-sources.md)).

## Scripts

A script is for what the tables cannot say. It is a Rust function that sees the
turn and answers it, built to WebAssembly. Kaguya's, in
`pack-scripts/eientei/night`, counts her turns and declares a wider card every
second one once the duel drags on.

```rust
use hakurei_script::{Answer, Turn};

fn count(turn: Turn) -> Answer {
    let turns = turn.memory.first().unwrap_or(&0) + 1;
    Answer { memory: vec![turns], declare: None }
}

hakurei_script::script!(count);
```

The server calls it when the turn of its owner begins, and then plays the turn as
always. `Answer` has all that a script can do: declare one of its cards for no
AP, and remember up to 16 numbers for the next turn. It has no clock and no
chance.

1. Add a crate `pack-scripts/PACK/NAME`, called `PACK-NAME`.
2. Give the script its cards with a `[[script]]` in `duels.toml`, and name it at
   a foe with `script = "NAME"`.
3. Run `pack-scripts/build.sh`, and commit the `.wasm` with the source.
4. Test it like `hakurei-script-host/tests/eientei.rs`, which also notices a
   `.wasm` that is older than its source.

A script that fails or takes too long has no say in that turn. The server logs
`script failed`, and the duel goes on.

## Ship it

The release workflow puts `packs/` into the image of the server and into the
downloads. Deploy both together: a player whose packs differ from the server's
reads in the chat that they should restart the game.

Two [feature flags](feature-flags.md) help when something goes wrong:
`content-packs` and `boss-scripts`.

## What's next

- [Story](design/story.md): what happened so far, and the rules for writing
- [Characters](design/characters.md) and [Lore](design/lore.md): who is who
