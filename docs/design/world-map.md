# Gensokyo World Map Structure (#78 planning)

> Canon-sourced overworld plan for the open-world slice. Data of record lives in
> `hakurei-content/src/scenarios.rs` (`ZONES`); this document explains the _why_
> and the evolution path. Canon refs: `lore.md` §2.

## Design decision: abstract overworld + instanced battles

The overworld is a **zone graph**, not one giant grid:

- Travel = a cheap server-authoritative state change ("player P is now in zone
  Z"), no tactical sim involved.
- Encounters instance a `Scenario` battle in an actor of its own (ADR-0010); on
  resolution the party returns to the zone it left.
- Rationale: preserves ADR-001 determinism (the battle sim never mixes with
  traversal), keeps zones cheap to add (pure data), and matches how canon
  presents Gensokyo — named regions connected by travel routes, not a continuous
  playing field.

A seamless single-grid Gensokyo would multiply the entity count per tick by the
population and force streaming/sharding into the sim — rejected for now (see
`scalability.md`).

## The map (shipped in PR #81)

```text
                        [Lunar Capital]           (raid, future)
                              |
   [Netherworld]---[Bamboo Forest]---[Human Village]
        (TH07)        (TH08)            |      \
                                        |       [Forest of Magic]*--+
                                       *|          (Marisa/PvP)     |
                              [Hakurei Shrine] <--------------------+ 2-link
                               login hub  |
                    +---------------------+---------------------+
                    |                                           |
              [Misty Lake] --- [Scarlet Devil Mansion]   [Youkai Mountain]*
                 (TH06 PvE)        (TH06 boss)              (TH10 PvP)  |
                    |                                           [Former Hell]
              chapter-1 spine                                  (TH11, future)

   * = PvP-contested territory    --- = bidirectional travel link
```

- **Hubs** (safe, no combat): Hakurei Shrine (login/return), Human Village.
- **PvE**: Forest of Magic (`skirmish`), Misty Lake (`misty_lake`), SDM
  (`scarlet_devil_mansion`) — the playable chapter-1 spine today.
- **PvP**: Youkai Mountain, Forest of Magic (faction contests; combat arrives
  with faction territory work).
- **Planned** (travelable, chapters not built): Netherworld (TH07), Bamboo
  Forest (TH08), Former Hell (TH11). Lunar Capital (TH15 raid) intentionally not
  yet in the graph — it should attach via Bamboo Forest when the raid is
  designed.

## Chapter progression overlay (#80)

Campaign order follows game release order, each chapter unlocking the next: TH06
(live) → TH07 Netherworld → TH08 Bamboo Forest → TH10 Youkai Mountain → TH11
Former Hell → TH15 Lunar raid. Zone `role` flips `Planned → Pve` as each
chapter's encounters land in the content crate. The incident told in each
chapter is our own: see [story.md](story.md).

## Traversal rules

1. Login always lands at Hakurei Shrine (barrier-crossing fiction, lore §6).
2. Travel is restricted to adjacent zones (no teleport; Yukari cards later may
   grant exceptions).
3. Entering a zone with an encounter does NOT auto-battle; battles start by
   explicit engagement so parties can form at hubs first.
4. Death/defeat returns the player to the Shrine (non-lethal duel canon, lore
   §5).

## What this deliberately excludes

No seamless grid, no zone art, no territory-control simulation, no mounts/fast
travel beyond adjacency, no weather/time-of-day layer. All are additive data or
client concerns once the graph proves out.
