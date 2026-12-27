# The open world of Gensokyo (#78)

> Data of record lives in `hakurei-content/src/zones.rs` (`ZONES`); this document
> explains the _why_. Canon refs: `lore.md` §2.

## Design decision: linked zone maps + instanced battles

The overworld is a **graph of zones**, and each zone is a small map that players
walk on:

- A zone is a grid of open and closed cells with named places. Walking is one
  checked change of the player's saved position; no tactical sim is involved.
- Exits join the zones. Walking to an exit leads to the exit back in the zone
  behind it.
- Encounters instance a `Scenario` battle in an actor of its own (ADR-0010). The
  player stays where they are, and a defeat brings them back to the shrine.
- Rationale: this keeps the battle sim deterministic, because it never mixes
  with traversal, keeps zones cheap to add (pure data), and matches how canon
  presents Gensokyo: named regions connected by routes.

There is one position for each player, in one database row. So every server shows
the same Gensokyo, and none of them owns a zone (ADR-0011).

A single seamless grid would multiply the entity count per tick by the
population and force streaming into the sim. It is rejected for now (see
`scalability.md`).

## The map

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
  (`bamboo_forest`).
- **No fights yet**: Youkai Mountain (TH10), Netherworld (TH07), Former Hell
  (TH11), Muenzuka (TH09).
- Lunar Capital (TH15 raid) is not in the graph. It should attach to the Bamboo
  Forest when the raid is designed.

## Places

| Kind        | What it is for                                                  |
| ----------- | --------------------------------------------------------------- |
| `Exit`      | The way to a linked zone. Players stand on it.                  |
| `Encounter` | A battle, named by its scenario. It never starts by itself.     |
| `Person`    | Somebody to talk to.                                            |
| `Landmark`  | Something to look at.                                           |

Players use a place from the cells around it. Places lie at least three cells
apart, so a player is at one place at most. Tests check this, that every open
cell can be reached, and that exits lead both ways.

To add a zone, add an entry to `ZONES` with its rows of terrain symbols, and an
exit in each zone it links to. Its colours are in `palette` in
`hakurei-app/src/zone_art.rs`; without an entry there it is green.

## Chapter progression overlay (#80)

Campaign order follows game release order, each chapter unlocking the next: TH06
(live) → TH07 Netherworld → TH08 Bamboo Forest → TH10 Youkai Mountain → TH11
Former Hell → TH15 Lunar raid. Zone `role` flips `Planned → Pve` as each
chapter's encounters land in the content crate. Walking is never locked. The
incident told in each chapter is our own: see [story.md](story.md).

## Traversal rules

1. New players start at Hakurei Shrine (barrier-crossing fiction, lore §6), and
   everybody returns to where they left.
2. Travel is restricted to adjacent zones (no teleport; Yukari cards later may
   grant exceptions).
3. Walking up to an encounter does NOT start a battle; battles start by explicit
   engagement so parties can form at hubs first. Away from every encounter, no
   battle starts at all.
4. Death/defeat returns the player to the Shrine (non-lethal duel canon, lore
   §5). The server does this in the transaction that ends the battle.
5. A player who starts a battle stays with it until it ends or they give up,
   which ends the battle as a defeat. Closing the game is no way out: they return to the
   battle when they sign in.

## What this deliberately excludes

No seamless grid, no territory-control simulation, no mounts/fast travel beyond
adjacency, no weather/time-of-day layer. All are additive data or client
concerns once the graph proves out.
