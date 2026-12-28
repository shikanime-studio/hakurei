# The open world of Gensokyo (#78)

> Data of record lives in `hakurei-content/src/zones.rs` (`ZONES`) and
> `land.rs`; this document explains the _why_. Canon refs: `lore.md` §2.

## Design decision: one scrolling land + instanced battles

Gensokyo is **one map** of 190 by 160 cells. The camera follows the player over
it, without borders or loading. The zones are regions of that map.

- The ground around each zone's places is drawn by hand. The country between
  the grounds grows from a fixed seed, and roads join them.
- The server and the client each grow their own copy, so only positions are on
  the wire. This works because `land.rs` uses integers only. A test keeps a
  checksum of the land; when it changes, server and client must ship together.
- The story needs its places to stay where they are, so the land is large but
  not endless. The Great Hakurei Barrier closes it: the last five cells before
  the edge are never open, and the client draws mist beyond.
- Encounters instance a `Scenario` battle in an actor of its own (ADR-0010). The
  player stays where they are, and a defeat brings them back to the shrine.
- Walking never touches the battle sim, which stays deterministic.

Every cell belongs to exactly one region, that of the nearest ground. A server
that has to own part of the world can own a region, and players do not see
where one ends. Today none has to: a player's position is one database row, so
every server shows the same Gensokyo (ADR-0011).

## The map

This shows which zones a road joins, not where they lie. Lines are roads.

```text
 [Former Hell]--[Youkai Mountain]*                [Scarlet Devil Mansion]
                       |                                   |
                       +-----------------+           [Misty Lake]
                                         |            |       |
 [Netherworld]    [Human Village]---[Hakurei Shrine]--+       |
       |               |                 |                    |
       +--[Bamboo Forest]                +--[Forest of Magic]*+
                                                   |
                                              [Muenzuka]

 * = PvP-contested territory (faction contests are not built yet)
```

- **Hubs** (safe, no combat): Hakurei Shrine (login/return), Human Village.
- **Encounters**: Forest of Magic (`skirmish`), Misty Lake (`misty_lake`),
  Scarlet Devil Mansion (`scarlet_devil_mansion`), Bamboo Forest
  (`bamboo_forest`), Netherworld (`netherworld_steps`), Youkai Mountain
  (`mountain_patrol`), Former Hell (`former_hell`), Muenzuka (`muenzuka`). Those
  of the last three belong to no chapter of the story.
- Lunar Capital (TH15 raid) is not in the graph. It should attach to the Bamboo
  Forest when the raid is designed.

## Places

| Kind        | What it is for                                              |
| ----------- | ----------------------------------------------------------- |
| `Encounter` | A battle, named by its scenario. It never starts by itself. |
| `Person`    | Somebody to talk to.                                        |
| `Landmark`  | Something to look at.                                       |

Players use a place from the cells around it. Places lie at least three cells
apart, so a player is at one place at most. Tests check this, that every open
cell can be reached, and that roads lead both ways.

To add a zone:

1. Add an entry to `ZONES`: the rows of terrain symbols of its ground, the
   `origin` cell of their top corner, its places, and its `roads`. Each road
   names the gate it leaves by, and the other zone needs a road back.
2. Say what grows around it in `wilds` in `land.rs`.
3. Give it colours in `palette` in `hakurei-app/src/zone_art.rs`; without an
   entry there it is green.
4. Put the new checksum in `the_land_is_always_the_same`.

A new zone takes country from its neighbours. The server moves players whose
cell is closed now to the entrance of their zone.

## Chapter progression overlay (#80)

Campaign order follows game release order, each chapter unlocking the next: TH06
(live) → TH07 Netherworld → TH08 Bamboo Forest → TH10 Youkai Mountain → TH11
Former Hell → TH15 Lunar raid. Zone `role` flips `Planned → Pve` as each
chapter's encounters land in the content crate. Walking is never locked. The
incident told in each chapter is our own: see [story.md](story.md).

## Traversal rules

1. New players start at Hakurei Shrine (barrier-crossing fiction, lore §6), and
   everybody returns to where they left.
2. Players walk everywhere; there is no teleport (Yukari cards later may grant
   exceptions). One walk is at most 48 steps. The client sends a longer way in
   parts, so a click on the map of Gensokyo can cross all of it.
3. Walking up to an encounter does NOT start a battle; battles start by explicit
   engagement so parties can form at hubs first. Away from every encounter, no
   battle starts at all.
4. Death/defeat returns the player to the Shrine (non-lethal duel canon, lore
   §5). The server does this in the transaction that ends the battle.
5. A player who starts a battle stays with it until it ends or they give up,
   which counts as a defeat. A friend who fights along plays on. Closing the game is no way out: they return to the
   battle when they sign in.

## What this deliberately excludes

No endless or random country, no territory-control simulation, no mounts or fast
travel, no weather or time-of-day layer.
