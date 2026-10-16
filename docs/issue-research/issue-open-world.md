## Goal

Grow the single battle arena into an **open Gensokyo**: a persistent overworld
of connected zones (Shrine → Human Village → Forest of Magic → Misty Lake →
SDM...) that players traverse between tactical battles.

## Why

- The North-Star is "one shared Gensokyo"; today the world is one battlefield at
  a time, with no travel, hub, or geography.
- `lore.md` §2 already enumerates the zones with hooks (hub/PvP/PvE tiers) — the
  design input exists; only the shell is missing.
- Campaign (#74-campaign) and progression both need a place to stand: chapters
  are _traveled_, hubs are where parties form.

## Proposed shape

1. **Zone graph** in the content crate: named regions with adjacency (Hakurei
   Shrine ↔ Human Village ↔ Forest of Magic; Lake → SDM...), each zone declaring
   its encounter set + role (hub / PvE / PvP).
2. **Overworld traversal**: moving between zones is a server-authoritative,
   cheap operation (no per-tick sim — travel is not combat). Battle entry =
   leaving the overworld for a scenario instance; exit returns you to the zone
   you left.
3. **Hub behavior**: Hakurei Shrine as login/return point; presence so players
   see each other in a zone (minimal now, real presence later).
4. **Client**: zone name/travel UI on the existing Bevy shell; battles render
   exactly as today.

## Non-goals (this slice)

No zone art, no instanced housing, no territory control. Zones are data + travel
semantics, not new rendering.

## Acceptance

Two clients in the same zone see each other's presence; either can travel Shrine
→ Lake and enter the misty_lake encounter from there; after victory they return
to the Lake. All existing tests green.

## References

- `docs/design/lore.md` §2 (zones), `gdd.md` user story 1
- Depends on: content crate (zone data lives there); feeds campaign +
  #73/#75-progression
