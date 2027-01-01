---
name: add-content
description:
  Use to add or change a person, a card of an opponent, a duel, a place, a zone,
  an item, an errand or a line of the story.
---

# Add content

Most content is data in `packs`, and needs no change of the program. The format
is in `docs/content-packs.md`: read it first.

| To add                                | Where                                         |
| ------------------------------------- | --------------------------------------------- |
| a person with cards, a duel, a place, a chapter | a pack. Copy from `packs/eientei`   |
| what the tables of a pack can't say   | a script in `pack-scripts`                    |
| a zone, or its roads                  | `hakurei-content/src/zones.rs`. Steps in `docs/design/world-map.md` |
| an item, or a material of a region    | `hakurei-content/src/items.rs`                |
| an errand                             | `hakurei-content/src/errand.rs`               |
| a picture of somebody                 | `hakurei-app/art/people.py`. Steps in `docs/design/asset-sources.md` |

1. Look the person or the place up in `docs/design/lore.md` and
   `docs/design/characters.md`.

2. Write the data. A number for a `class` has to be new:

   ```sh
   git grep -n "class = " packs
   ```

3. Check it. This reads all packs and the whole land:

   ```sh
   cargo test -p hakurei-content
   ```

4. See how hard a new duel is. This plays every duel there is, prints the health
   that is left, and fails if somebody new would lose:

   ```sh
   cargo test -p hakurei-core --test live_pacing -- --nocapture
   ```

5. Play it, by its name:

   ```sh
   HAKUREI_SCENARIO=eientei_moon cargo run -p hakurei-server -- --addr 127.0.0.1:50051
   ```

## Never change what is saved

These names are in the database, so they stay as they are once they are on
`main`:

- the `id` of a step of the story, and of an errand
- the `class` of a person, and the names of cards that players choose
- the `id` of a zone, a place, a duel and an item

Add a step at the end of its chapter. Take a step out only when the task says so.

## Write the text

- Every line is our own. Never copy a line, a melody or a picture from the games,
  the books, or another fan's work.
- The player is "you", and is never described.
- Nobody dies in a duel, and who loses can come back.
- One or two sentences for a line, and at most seven lines for a scene.
- The fonts hold Latin letters and few kanji. Any other one shows as an empty box:
  `docs/design/asset-sources.md` says how to add it.

The rules and the story so far are in `docs/design/story.md`.

## When the land moves

`the_land_is_always_the_same` keeps a sum of every cell. A change of the ground
changes it: put the new sum there. Then server and game have to go out together.
