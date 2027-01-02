# Story

The story is one ordered list of steps. Each chapter is in the `story.toml` of a
content pack ([Content packs](../content-packs.md)): `packs/mansion`,
`packs/netherworld` and `packs/eientei`. This page says what it is about and
which rules it follows, and leaves the text to those files.

## Premise

You keep the records of the Hakurei Shrine. A spell card duel begins when a card
is called by its name, and the names are going missing. Reimu and Marisa do the
fighting; you write down what things are called, and a name that you have
written down holds.

The player is always "you" and is never described, because Reimu and Marisa are
the characters on the board.

## Chapters

1. **The Nameless Cards** (`ch1_th06`): shrine, Forest of Magic, Misty Lake,
   Scarlet Devil Mansion. Cirno's ice double cannot be dismissed, because the
   card that made her has no name. Remilia buys up blank cards to name them
   herself. The names turn out to be borrowed, not erased.
2. **The Borrowed Names** (`ch2_th07`): Human Village, Bamboo Forest,
   Netherworld. Yuyuko lent the names to the dead who were buried without one,
   so that they could be called to the table for one evening. The player gives
   them new names, and one to the ice double as well.
3. **The Night Without an End** (`ch3_th08`): village, Scarlet Devil Mansion,
   Bamboo Forest, Eientei. One card stayed blank after chapter 2. It is
   "Everybody Home", which Reimu calls to end every feast, and without it nothing
   finishes. Marisa blames Sakuya, wrongly. Kaguya took the card to keep one game
   with Tane going, an old woman of the village who came for the last time. Tane
   is the one who asks for the game to end.

A newspaper dated tomorrow arrives at the end of chapter 3, which is where the
fourth one can begin.

Tane and Rime, the ice double, are characters of our own.

The chapters keep the order, regions and bosses of the campaign plan (#80). They
do not retell the games: each one is an incident of our own, some time later.

## Rules for writing

- Original text only. Characters, places and the duel rules come from Touhou
  Project; plots, lines and new card names are ours. Copy nothing from the games
  or books, and nothing extracted from them. The
  [guidelines for fan creators](https://touhou-project.news/guideline/) (Japanese)
  also ask that a work says it is a fan work, which the prelude does.
- Nobody dies in a duel, and the one who loses it can come back.
- One or two sentences for each line, at most seven lines for each scene.
- Describe only what the board shows. The forest and lake duels field two
  Cirnos, so the story explains why there are two.

## How a step works

A step has a place (`zones.rs`) and an objective.

- **Talk**: the player stands at the place and hears the lines. The client then
  calls `StoryService.FinishTalk`, and the server checks the place and the
  order.
- **Win**: `SelectCharacter` at the place starts the duel of the step instead of
  what is usually there, and the battle remembers its step. When it ends in a
  win, `BattleStore::save` credits the step in the same transaction as the XP.
  After a loss or a draw the step stays open.

The client names the goal above the land and marks it red on the map of
Gensokyo.

Travel is never locked, so a player can meet a boss before the story gets there.
That win counts for XP and not for the story, and neither does a win against the
same opponents somewhere else.

The server saves the id of the last finished step in the `story` table. **Never
rename a step that has shipped**: the server would not know where its players
are, and their story would rest until the id is back. Add new steps at the end.

## Duels made for the story

| Scenario            | Opponents                    | Wins when it was made    |
| ------------------- | ---------------------------- | ------------------------ |
| `sdm_front_garden`  | Meiling and a fairy          | 56 of 72                 |
| `netherworld_steps` | Youmu                        | 64 of 72                 |
| `netherworld_boss`  | Yuyuko (three hands), Youmu  | 62 of 72                 |
| `bamboo_fire`       | Mokou (two hands)            | 66 of 72                 |
| `eientei_gate`      | Reisen and Tewi              | 62 of 72                 |
| `eientei_moon`      | Kaguya (three hands), Eirin  | 48 of 72                 |

Kaguya also follows a script: from her eighth turn on, every second turn, she
declares a card that marks more cells each time. Only slow duels see it, and the
gate above plays without it.

They were measured when each duel was made, with the four play styles of
`hakurei-core/tests/leveled_balance.rs` at three levels, with six seeds each. That
test itself plays other duels.
