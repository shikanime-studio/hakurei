---
name: change-rules
description:
  Use to change how a duel works or how hard it is. Rules, cards, the computer's
  moves, bosses, levels and experience, and the tests that guard the balance.
---

# Change a rule of the duels

1. Read "Spell card duels" in `docs/design/gdd.md`, and ADR-0012 when it is about
   declared cards.

2. Find the place:

   | To change                            | Edit                                       |
   | ------------------------------------ | ------------------------------------------ |
   | what a command does                  | `hakurei-core/src/world/sim.rs`            |
   | the cards of Reimu and Marisa        | `hakurei-core/src/world/character.rs`      |
   | what the computer does in its turn   | `hakurei-core/src/world/ai.rs`             |
   | levels, experience, spell points     | `hakurei-core/src/progression.rs`          |
   | how enemies grow with the level      | `hakurei-content/src/tier_scaling.rs`      |
   | the cards of somebody in a pack      | `packs/<pack>/characters.toml`             |
   | the answer of a boss to heavy damage | `counter` there, or `boss_counter` in `hakurei-content/src/boss_attachments.rs` |

3. Write the test first, in the file of `hakurei-core/tests` that fits:
   `declared_cards.rs`, `battle.rs`, `grid_spellcard.rs`.

4. Make the change.

5. Run all tests of both crates, and look at the balance:

   ```sh
   cargo test -p hakurei-core -p hakurei-content
   cargo test -p hakurei-core --test leveled_balance -- --nocapture
   cargo test -p hakurei-core --test live_pacing -- --nocapture
   ```

6. Put the numbers from before and after in the pull request.

## Rules

- **`step` stays pure.** No clock, no chance, no network, no log. The same world
  and command give the same answer on every server.
- **What is refused changes nothing**, and gives `[Event::Rejected]`.
- **`World` is saved as JSON** after every command. A new field needs
  `#[serde(default)]`, or duels that run now can't be loaded.
- **No switch for a rule inside a duel.** Turning it off would change duels that
  are being played.
- **Draw it.** What the player has to react to is on the screen in the same pull
  request: the skills `change-the-wire` and `change-the-screen`.

## Judge the balance

- `leveled_balance` plays four duels at several levels. Each has to end, and each
  level stays inside its bounds. Never move a bound to make it pass.
- The players in it and in `population_playtest` take one action in a turn. People
  use all their points. `live_pacing` plays whole turns, in every duel there is:
  judge real duels by that.
- More health or damage for the enemies hurts beginners most, and hardly touches
  who plays well. Prefer something to react to.
- When a change says that it makes a boss more of a threat, a number has to show
  it: the distances and the damage that `leveled_balance` prints.
