# Hakurei game design document

Hakurei is an online tactical RPG set in one shared Gensokyo. Players resolve
Touhou-style incidents through turn-based spell card duels, alone or in pairs.

> Accepted as a first version on 2026-12-27. Parts marked **Proposed** are
> design ideas that no decision record covers and that nobody has tested.
> `NORTH-STAR.md` and the ADRs win where they disagree with this page. For what
> the code does today, read [architecture.md](architecture.md) and
> [data-model.md](data-model.md).

## Vision

**The fantasy:** something is wrong with Gensokyo, and tonight you go out with
Reimu and Marisa to find out why.

Touhou already has the shape of a quest game: an incident breaks the peace,
someone investigates, the culprit is beaten in a formal duel, and life goes on.
Hakurei keeps that shape and moves the duel from reflexes to tactics.

### Pillars

1. **The duel is a conversation.** Both sides announce their cards. You win by
   reading the pattern and answering it, not by having bigger numbers.
2. **Danmaku you can think about.** Bullet patterns become marked cells on a
   grid. Dodging, grazing and breaking a card are all deliberate moves.
3. **One Gensokyo.** Every player shares one world and never picks a server.
4. **Losing is part of the story.** Duels are not fatal, rematches are expected,
   and defeat never takes away what you own.
5. **Quiet between incidents.** Tea at the shrine and village gossip matter as
   much as fights, because calm is what an incident interrupts.

When a feature serves none of these, leave it out.

### What Hakurei is not

- Not a shooter. No reflex is ever tested.
- Not a collection game. No random draws for characters, and nothing for sale.
- Not a replacement for the official games. It assumes no Touhou knowledge and
  points players to the originals.

## The Touhou universe

Gensokyo is a sealed land in Japan where youkai, gods, ghosts and a small human
village live under an uneasy, playful peace. That peace, and the formal duels
that protect it, are what the whole design rests on.

### The world in brief

- **The seal.** The sage Yukari Yakumo first drew weakened youkai into Gensokyo.
  The [Great Hakurei Barrier](https://en.wikipedia.org/wiki/Touhou_Project), a
  "barrier of common sense", later cut it off from the outside. A
  [fan encyclopedia](https://zh.moegirl.org.cn/en/%E5%B9%BB%E6%83%B3%E4%B9%A1)
  dates the barrier to 1885.
- **What washes in.** Things the outside world has lost or forgotten turn up in
  Gensokyo, from extinct animals to old tools.
- **The balance.** Youkai no longer hunt the villagers freely, and humans still
  need to fear youkai a little. Each side needs the other.
- **The shrine.** The Hakurei Shrine stands on the border. Its maiden, Reimu,
  keeps the barrier and resolves incidents.
- **Incidents.** A powerful resident does something that touches everyone: hides
  the sun, steals the spring, swaps the Moon. The motive is usually personal,
  often petty, sometimes sad.
- **Afterwards.** Beaten culprits become neighbours. Former bosses return as
  allies, rivals and drinking company.

### The spell card rules

These are the most useful piece of lore for a tactics game, because they already
read like a rulebook. They come from the in-universe history book
[Perfect Memento in Strict Sense](https://en.touhouwiki.net/wiki/Perfect_Memento_in_Strict_Sense/Reimu_Hakurei)
and a
[Japanese summary](https://dic.nicovideo.jp/a/%E3%82%B9%E3%83%9A%E3%83%AB%E3%82%AB%E3%83%BC%E3%83%89)
of the original proposal. The rules followed a vampire's attempt to seize
Gensokyo, and let weak humans challenge strong youkai without ending the world.

| Rule in the fiction                             | Rule in Hakurei                                                             |
| ----------------------------------------------- | --------------------------------------------------------------------------- |
| Name your cards, and how many, before the duel  | Both sides see the other's deck and card count when a duel starts           |
| Surprise attacks are not allowed                | Big cards are declared a turn early and mark the cells they will hit        |
| Beauty counts, and pointless attacks are banned | Grazing a pattern is rewarded, and stalling is punished                     |
| You lose when all your cards are broken         | A boss is a stack of named cards, and breaking the last one wins            |
| The loser concedes, even with strength left     | Nobody dies. The loser yields and talks                                     |
| The winner takes only what was agreed           | The reward is shown before the duel, and nothing is ever taken from a loser |
| Rematches are expected                          | A rematch is always open, and costs nothing                                 |

### Tone

- Light on the surface, old and melancholy underneath.
- Characters are witty, self-interested and rarely evil. Nobody gives speeches
  about good and evil.
- Comedy comes from great power used for small reasons.
- Write original dialogue in this spirit. Never copy lines from the games or
  books.

### Naming cards

An official card name is a sign plus a title, such as
[Love Sign "Master Spark"](https://hisouten.koumakan.jp/wiki/Marisa_Kirisame/Spell_Cards)
or [Ice Sign "Icicle Fall"](https://en-dic.pixiv.net/a/Cirno). Four names in the
game do not follow this and need real titles: "Love Sign", "Stars", "Cold Sign"
and "Colorful Sign".

## How it plays

A session is one trip through the loop below. Aim for 15 to 25 minutes, with a
normal duel of 5 to 8 minutes and a boss of 10 to 15 (**Proposed**, untested).

```mermaid
flowchart LR
  gather["Gather<br/>rest, meet, set your cards"] --> explore["Explore<br/>talk, search, follow clues"]
  explore --> duel["Duel<br/>read, dodge, break cards"]
  duel -->|win| resolve["Resolve<br/>the culprit yields and talks"]
  resolve --> grow["Grow<br/>new cards, a new zone"]
  grow --> gather
  duel -->|"defeat, nothing lost"| gather
```

| Time scale  | What the player does                                       | What pulls them on                                 |
| ----------- | ---------------------------------------------------------- | -------------------------------------------------- |
| One turn    | Spends action and movement points to dodge, graze or break | A declared card about to land                      |
| One duel    | Works out the opponent's cards                             | The next named card                                |
| One session | Follows one step of an incident                            | The culprit's reason                               |
| Weeks       | Finishes chapters, builds decks, helps a faction           | A new region, a new character, the shared incident |

## Who you play

You are the record keeper of the Hakurei Shrine. Duels begin when a card is
called by its name, and a name that you write down holds. Reimu, Marisa and
others do the fighting. You decide who fights and with which cards.

This is the premise of the story (#493), and it solves a problem that a shared
world creates. If players _were_ Reimu, a hundred Reimus would queue to talk to
Reimu.

- **In the world**, you walk as yourself, with your own name and look
  (**Proposed**).
- **In a duel**, you play as real Touhou characters. The North Star's promise
  that you select a Touhou character stays true.
- **Your deck is your ledger.** Learning a card means writing down its name,
  which ties progression to the story.
- **You are never described in dialogue**, so any player fits.

## Spell card duels

A duel is a turn-based fight on a grid, modelled on Dofus. Each turn gives a
fixed budget of action points (AP) for cards and movement points (MP) for steps.
The goal is that every turn asks one question: do I dodge this, graze it, or
break it?

### Rules in place

- Boards are 10 to 14 cells on a side. Diagonals count as one step for range.
- Units act one after another. Unspent points are lost at the end of the turn.
- An illegal command is refused and changes nothing.
- Cards hit one cell, a cross, a square around the target, or a beam that runs
  from the caster. They damage, freeze, drain, push, pull or leave a lingering
  field.
- Strong cards rest for a number of the caster's own turns.
- Bosses swap to a new set of cards as their health falls.
- After 12 turns without damage, everyone starts losing 5 health a turn, so no
  duel stalls forever.

### Touhou mechanics on a grid

[ADR-0012](../adr/0012-declared-spellcards.md) covers the first four rows. The
rest are **Proposed**.

| In the shooters                      | On the grid                                                                                               | The choice it creates                     |
| ------------------------------------ | --------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| A boss declares a named card         | The card marks its cells and goes off when the caster's next turn starts                                  | Leave, stay and take it, or stop it       |
| A cornered boss reveals another card | A boss who loses too much health in one round answers with a counter card that cannot be broken by damage | Attack with everything, or keep a way out |
| Break the card before time runs out  | It breaks if the caster loses 20% of its maximum health, is frozen or enters a new phase                  | Spend the turn on attack or on safety     |
| Graze bullets for a bonus            | An attack that lands next to you without hitting gives 1 AP next turn, up to 3                            | Stand close to danger for tempo           |
| Focus: slow, precise movement        | Give up remaining MP to add range to the next card                                                        | Position now or power now                 |
| A bomb clears the screen             | One emergency card per duel cancels a pattern around you                                                  | When to use the only one                  |
| Last Spell                           | A boss's final card must be survived for a set number of turns                                            | Endurance instead of damage               |

### Balance rules

- **Show danger in one style.** Cells about to be hit look the same for every
  caster, on every map, with shape as well as colour.
- **Graze must stay a bonus.** 3 extra AP on a budget of 7 or 8 is around 40%,
  so watch it closely.
- **Freeze sets things up.** It never locks a unit out two turns in a row.
- **Enemies on one side are allies.** A boss never targets her own guards.
- **No damage race.** If ignoring declared cards is the fastest win, the numbers
  are wrong.

### Difficulty targets

Measure each fight with two bots: one that only spends its points on damage, and
one that also reacts to declared cards. The gap between them shows how much
thinking is worth. These targets are **Proposed**.

| Fight                           | Damage-only bot wins | Reacting bot wins |
| ------------------------------- | -------------------- | ----------------- |
| First two fights                | 90%                  | 100%              |
| Normal fight at the right level | 60%                  | 90%               |
| Chapter boss                    | 20%                  | 65%               |
| Optional extra boss             | 5%                   | 40%               |

Difficulty settings borrow the names Easy, Normal, Hard and Lunatic. Harder
settings add marked cells and new cards before they add health.

A fight already gets easier for a player who keeps losing it. From the second
loss or draw, its enemies weaken a step each time, up to three steps, and a win
takes one step back.

Bosses also answer strong play inside the fight. From level 3, one that loses
enough HP in a single round declares a counter card that damage cannot break. A
player who takes one action per turn never sets it off, and the first easing
step removes it.

## Characters

Each character answers danger in their own way, so a pair covers what one
cannot. Points match the code.

| Character | AP / MP | Answers danger by                             | Weak at                           | Status   |
| --------- | ------- | --------------------------------------------- | --------------------------------- | -------- |
| Reimu     | 7 / 5   | Pushing foes away and sealing single targets  | Reaching far corners              | Playable |
| Marisa    | 8 / 4   | Breaking cards from range with heavy beams    | Moving out of trouble             | Playable |
| Cirno     | 7 / 6   | Freezing foes and slipping between cells      | Raw damage                        | Opponent |
| Meiling   | 8 / 4   | Holding the front and hitting hard up close   | Anything at range                 | Opponent |
| Remilia   | 8 / 4   | Draining health and claiming ground with mist | Reaching more than one far target | Boss     |

Cirno and Meiling are the cheapest to make playable next, because their cards
exist. Later characters each bring one new rule (**Proposed**):

- **Sakuya:** delay or repeat a turn.
- **Youmu:** dash through a line of cells.
- **Alice:** place dolls that act on their own.
- **Sanae:** move allies and shift declared patterns.
- **Yukari:** swap two places on the board. Best kept for the very end.

**Rule for new characters:** they join only if they change how a duel is played.
Beating someone, then having them fight beside you, is a Touhou tradition and
the best way to unlock them.

## Progression

Growth should widen choices before it raises numbers. Today a new player owns
one card, so their first duels hold no decision.

|                         | Today                                                             | **Proposed**                                                       |
| ----------------------- | ----------------------------------------------------------------- | ------------------------------------------------------------------ |
| Starting hand           | 1 card                                                            | 3 cards: a plain attack, a way to move or control, and a signature |
| Deck size               | 2 cards at level 3, 3 at level 5                                  | 4 at level 3, 5 at level 5, 6 at level 9                           |
| Cards per character     | 3 or 4                                                            | 8 to 10, so decks differ between players                           |
| Points at higher levels | +1 AP at level 5, more AP at levels 7 and 9, and +1 MP at level 9 | Unchanged                                                          |
| Spell points            | One per level gained for each character, up to 5 per card         | Unchanged, and refunded at the shrine                              |
| Experience              | 100 for a win, 60 for a loss, falling with repeats                | Same shape, scaled by the fight's level and difficulty             |

New cards come from people and events, never from random packs. Beating a boss
lets you record a card inspired by hers. Friends teach the rest as the story
moves on. This suits Marisa in particular, who is known for "borrowing" other
people's magic.

## The world

Gensokyo is a set of linked zones. Each is a small map to walk around, with
people to talk to, places to search and other players in sight. Duels open on
their own board, so travel stays quick. [world-map.md](world-map.md) has the
zones and the roads between them.

- **Hubs are safe.** No duel can start at the shrine or in the village.
- **Story opens chapters, not roads.** Players may walk ahead and look around.
  Beating a boss early earns experience and does not advance the chapter.
- **Every zone needs three things:** one person worth talking to, one sight
  worth stopping for, and one thing that changes after its incident.
- **The world remembers (Proposed).** Once you finish chapter 1, the fairies'
  blank card stall is gone from your lake shore.

## The campaign

Hakurei tells its own incidents, set some time after the official ones. Each
chapter visits the region and residents of one game and treats that game's story
as history. That gives fans something new, and it avoids showing the games'
endings, which ZUN's rules forbid.

The thread through every chapter is names. Without its name, a card is only
something that hurts people.

| Chapter                               | Region, and the history behind it                                                                                                                     | Hakurei's incident                                                                                                           | New duel rule (**Proposed**)                                      |
| ------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| 1. The Nameless Cards                 | Misty Lake and the Scarlet Devil Mansion, once the source of [a red mist that hid the sun](https://en.wikipedia.org/wiki/Embodiment_of_Scarlet_Devil) | Card names are vanishing, and Remilia buys the blank cards to name them herself                                              | Mist lingers on cells and spreads                                 |
| 2. The Borrowed Names                 | The village and the Netherworld, whose mistress once [stole the spring](https://en.wikipedia.org/wiki/Perfect_Cherry_Blossom)                         | Yuyuko lent the names to the nameless dead, so they could be called to one feast                                             | Both sides race for falling petals                                |
| 3. The Night Without an End           | The bamboo and Eientei, whose exiles once [swapped the Moon](https://en.wikipedia.org/wiki/Imperishable_Night)                                        | The one card still missing is a card that ends things. Without it, meals, quarrels and nights in the bamboo refuse to finish | A clock runs toward dawn, and slow play costs time                |
| 4. Tomorrow's News (**Proposed**)     | Youkai Mountain, where a new shrine once [fought for faith](https://en.wikipedia.org/wiki/Mountain_of_Faith)                                          | The tengu paper prints duels before they happen, and people act them out because they believe it                             | Wind pushes everyone each round                                   |
| 5. Cold Springs (**Proposed**)        | Former Hell, where [a borrowed sun](https://en.wikipedia.org/wiki/Subterranean_Animism) once overheated                                               | The hot springs run cold, and grudges long put away come back up                                                             | Heat builds on cells, and Satori plays your own cards back at you |
| Raid. The Moon's Claim (**Proposed**) | The Lunar Capital, [once under siege](https://en.wikipedia.org/wiki/Legacy_of_Lunatic_Kingdom)                                                        | The Moon claims every nameless thing in Gensokyo                                                                             | Four players, with patterns too wide for two                      |

Chapters 1 to 3 are written ([story.md](story.md)). Chapters 4 and 5 and the
raid are seeds, not scripts.

- **Beats.** Something is odd, someone blames the wrong person, a duel at the
  door, a duel with the lieutenant, the culprit, then a drink together.
- **Culprits have a point.** The best ones did something wrong for a reason the
  player can feel.
- **Extra bosses.** Each official game hides a harder character after its
  ending, such as Flandre or Yukari. Hakurei does the same as an optional duel.
- **Three outcomes.** Every story duel is written for a win, a loss and a draw.

**The shared incident.** Personal chapters let everyone see the story at their own
pace. Every third week, one incident also touches the whole world. This is in the
game:

- The sky changes for all, in every region and in every duel: a scarlet mist, a
  winter that does not end, or every flower at once. They take turns.
- Every duel that anybody wins at an encounter counts toward ending it. It takes
  three quarters as many as were won in the week before, and at least 30, so that
  it grows with the number of players and leaves some days for the feast.
- When it is over, the sky clears, and there is a feast at the torii gate until the
  week ends. Whoever won one of these duels finds 30 offerings there, once. Nobody
  gets more for more duels, because everybody should come.
- If the players do not end it, it goes away on Monday, and there is no feast.
- The newspaper says how it ended, and who won most duels against it.

Still **Proposed**: an incident with its own opponent, and one that belongs to a
new chapter.

## Playing together

- **Pairs are the basic party.** In _Imperishable Night_, humans and youkai
  resolve the incident
  [in pairs](https://en.wikipedia.org/wiki/Imperishable_Night). Two players each
  take one unit, and a player alone controls both.
- **Nobody gets stuck.** Turns last 60 seconds. Whoever lets one pass has 10 seconds
  for the next, and then the server plays it, as long as their partner still plays.
  Any action of their own in those 10 seconds brings them back, with a whole turn.
  The server does not play for an opponent. This is in the game.
- **Sparring.** Any two players outside a hub can agree to a duel. Both see each
  other's cards, and nothing is won or lost. Whoever is asked has the first turn,
  and the other 7 more health for it. This is in the game.
- **Ranked duels.** One against one, from anywhere. Whoever looks for one meets the
  waiting player who is nearest in rating, or waits up to three minutes. Everybody
  has level 5, without spell points or items, so that neither levels nor crafts
  decide. The winner takes rating from the loser, and more from a better one. Only
  three duels a day of the same two players count. A rating brings a title and a
  place in the list, and nothing that makes a player stronger. This is in the game.
  Three against three comes later.
- **Raids.** Four players, and only once pairs feel good.

### Faction contests

Youkai groups compete for faith and influence, not land won by war. The fourth
game's incident is exactly that: a rival shrine after everyone's faith.

The first contests are in the game:

- Two sides compete: the magicians of the Forest of Magic and the mountain folk of
  Youkai Mountain. Both regions are contested, each for itself. The Hakurei Shrine
  stays neutral and referees.
- Players support a side and earn it faith by winning duels in these regions, also
  those of the story, and by doing errands there. Practice and
  sparring do not.
- The side that earned more in a week leads the region in the next one. Its banners
  stand there, its lanterns have its colour, and its festival has a market, which
  everybody can use. Nobody gains combat power. After a tie, nobody leads.
- A win brings 2 faith, or 3 to the side that does not lead there, so that a
  small side can come back.
- Players choose a side at most once a week, so that nobody joins the winners on
  Sunday. Supporting one does not limit which characters you play.

### Errands

Every day, three people in Gensokyo ask for a small thing. This is in the game:

- Everybody has the same errands, so that players can talk about them and trade for
  them. New ones come at midnight UTC.
- Two people want three of a material each. They give 25 offerings for it. Whoever
  does not like the duels of that region can buy the material on the market.
- One wants a message carried to somebody else, for 15 offerings. This needs no duel,
  so it is something to do with ten minutes and no wish to fight.
- Each errand can be done once. A message that is not delivered by midnight is worth
  nothing any more. Nothing is lost by staying away for a day, and there is no reward
  for doing all three or for many days in a row.
- An errand that somebody in a contested region asks for earns the player's side as
  much faith as a won duel there.

## Economy and social life

Trade should give players reasons to visit places and need each other. It never
sells power. All of this section is **Proposed** and comes after the first two
chapters. Materials and offerings from duels, trades between two players, one item of each
craft, the market, the donation box, the newspaper, the first faction contests and errands are in the game already.

- **Offerings** are the everyday currency, earned from duels and errands. The
  shrine's donation box is a running joke and the main way to spend them.
- **Materials** come from zones and match them: lake ice, forest mushrooms,
  bamboo, mountain scrap.
- **Three crafts** cover the start: talismans at the shrine, potions in the
  forest, and tools from the kappa. Each changes a duel in a small way, with one
  item per duel.
- **Market** in the Human Village, run by players, with a small fee. Players sell
  in lots for a fixed price, look from anywhere, and buy in the village or at a
  festival. The fee
  is a twentieth of the price and leaves the game. Nobody learns who sells.
- **The newspaper.** The tengu print a weekly paper of real events: first
  clears, faction results, famous losses. Of losses it says which duels are the
  hardest, never who lost. It also names who gave most to the shrine.
- **Clubs and rooms** come last.

## Look, sound and feel

Gensokyo is quiet, dusky and made of ink, paper and vermilion. Danmaku is the
one bright thing in it. The art direction (#495) has the details.

- **Interface:** washi-paper panels on deep indigo. Vermilion marks the main
  action and gold marks whose turn it is. Names and titles use a serif display
  face.
- **Cards** look like paper talismans. Declaring one unrolls a banner with its
  full name and its caster.
- **Bullets carry identity by shape and colour:** red and white amulets for the
  shrine, yellow stars for magicians, ice-blue shards for ice.
- **Danger** has one look across the whole game: a high-contrast outline and a
  pattern, never colour alone.
- **Zones** take their palette from their history: scarlet haze on the lake and
  mansion, pale cherry on snow in the Netherworld, cold moonlight in the bamboo.
- **Pace:** a declaration may take a second. A normal move should not. Every
  animation can be skipped.
- **Sound:** original music only, with a theme for each zone and culprit. A card
  breaking needs the most satisfying sound in the game.
- **Text:** short lines, two or three to a box, and a glossary for newcomers.

## Fan-work rules

Hakurei can only exist inside ZUN's guidelines for fan works. The
[Japanese page](https://touhou-project.news/guideline/), updated on 31 May 2024,
is newer than the [English one](https://touhou-project.news/guidelines_en/) from
November 2020, so follow the Japanese one.

| The guidelines say                                                                               | What Hakurei does                                                                 |
| ------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------- |
| State clearly that the work is a Touhou fan work                                                 | A line on the title screen, the README and every download page                    |
| Do not pass for an official title                                                                | Own logo and own art style                                                        |
| Use no material from the games except screenshots and play videos, and never show endings        | All art, music and text are original or public domain (CC0)                       |
| Do not use other fans' work without permission                                                   | Same rule, with sources recorded in the asset notes                               |
| Browser and phone games must be free. Adverts are allowed                                        | Free on every platform, with no adverts and nothing for sale                      |
| In general, do not crowdfund                                                                     | No crowdfunding                                                                   |
| Distribute only where the originals are sold or where permitted, which includes indie game sites | Release on an indie game site such as itch.io. GitHub downloads are not mentioned |
| Companies working for profit must ask first                                                      | Stay a personal, non-profit project, or ask                                       |

The guidelines do not mention online games with a shared server, so that case is
unclear. This is a reading of the published pages, not legal advice.

## Order of work

Finish one excellent chapter before adding breadth. Each step ends with
something a new player can try.

| Step                    | What it contains                                                               | Done when                                                                      |
| ----------------------- | ------------------------------------------------------------------------------ | ------------------------------------------------------------------------------ |
| 1. A duel worth playing | Declared cards, graze, breaking, enemy turns that matter, a starting hand of 3 | The two bots land near the difficulty targets                                  |
| 2. Chapter 1            | Shrine, forest, lake and mansion to walk through, full story, new look         | A newcomer finishes it without help and can explain why the names went missing |
| 3. Together             | Pairs, turn timer, sparring                                                    | Two people finish chapter 1 together, even if one disconnects                  |
| 4. Chapter 2 and decks  | Netherworld, a third playable character, 8 cards or more each                  | Two players with the same character bring different decks                      |
| 5. A living Gensokyo    | Offerings, crafts, faction contests, the first shared incident                 | Players return in weeks with no new story                                      |
| 6. Further incidents    | Chapters 3 to 5, ranked duels, the raid                                        | Each chapter ships with its own duel rule                                      |

### How to tell it works

- **Understanding:** 8 in 10 new players win their first duel, and can say what
  the marked cells meant.
- **Choice:** no card appears in more than 70% of decks for its character.
- **Pace:** half of chapter boss duels end within 15 minutes.
- **Generosity:** most players who lose to a boss try again straight away.

These numbers are **Proposed** starting points. None has been measured.

## Coverage of the user stories (issue #1)

| Story                                          | Where it is covered                                      |
| ---------------------------------------------- | -------------------------------------------------------- |
| 1, 9. One shared, authoritative Gensokyo       | [The world](#the-world), ADR-001                         |
| 2. A Touhou character with its own cards       | [Who you play](#who-you-play), [Characters](#characters) |
| 3, 4, 10. Dofus-like grid duels with AP and MP | [Spell card duels](#spell-card-duels), ADR-002, ADR-0012 |
| 5, 8. Learn cards, and keep progress           | [Progression](#progression), ADR-004                     |
| 6. Fights against youkai bosses                | [The campaign](#the-campaign)                            |
| 7. Faction against faction                     | [Faction contests](#faction-contests)                    |

## Sources

Lore was read on 27 December 2026. Ideas for later characters and some
personality notes rest on general series knowledge, not on a page listed here.

- Setting and games:
  [Touhou Project](https://en.wikipedia.org/wiki/Touhou_Project),
  [Embodiment of Scarlet Devil](https://en.wikipedia.org/wiki/Embodiment_of_Scarlet_Devil),
  [Perfect Cherry Blossom](https://en.wikipedia.org/wiki/Perfect_Cherry_Blossom),
  [Imperishable Night](https://en.wikipedia.org/wiki/Imperishable_Night),
  [Mountain of Faith](https://en.wikipedia.org/wiki/Mountain_of_Faith),
  [Subterranean Animism](https://en.wikipedia.org/wiki/Subterranean_Animism),
  [Legacy of Lunatic Kingdom](https://en.wikipedia.org/wiki/Legacy_of_Lunatic_Kingdom)
- Spell card rules:
  [Touhou Wiki on Perfect Memento in Strict Sense](https://en.touhouwiki.net/wiki/Perfect_Memento_in_Strict_Sense/Reimu_Hakurei),
  [Niconico encyclopedia, in Japanese](https://dic.nicovideo.jp/a/%E3%82%B9%E3%83%9A%E3%83%AB%E3%82%AB%E3%83%BC%E3%83%89)
- Places and dates:
  [Moegirlpedia on Gensokyo](https://zh.moegirl.org.cn/en/%E5%B9%BB%E6%83%B3%E4%B9%A1)
- Fan-work rules:
  [guidelines in Japanese](https://touhou-project.news/guideline/),
  [in English](https://touhou-project.news/guidelines_en/),
  [report on the 2024 update](https://news.denfaminicogamer.jp/news/2405312k)
- Tactics comparisons: [Dofus](https://en.wikipedia.org/wiki/Dofus),
  [a review of Fantasy Maiden Wars](https://www.tech-gaming.com/fantasy-maiden-wars/),
  an earlier Touhou tactics game praised for patterns that punish poor
  positioning and faulted for a sprawling cast and story
- The game itself:
  [the Hakurei repository](https://github.com/shikanime-studio/hakurei) as of 27
  December 2026
