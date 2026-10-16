## Problem

`FACTION_HAKUREI` declares no relations in `character.rs factions()`. The
targeting resolver treats this as "no friends," so same-faction units are
hostile by omission. In the skirmish capture, `e0` (Reimu) and `e1` (Marisa) are
Hakurei faction and scenario-designated allies, yet Reimu opens artillery on
Marisa from `t1` (beat sheet lines t1-t19) and lands the killing blow at `t53`
(`DEATH e1`). `Mountain won 100% of recorded skirmish matches this session` —
the outcome is a structural artifact of the missing relation flag, not skill or
matchup.

Critic-panel convergence: Touhou Lore (#1), Dofus Tactician (#4), Playtester
Advocate (#1/#3/#4) all name this as a root cause.

## Acceptance

- [ ] `Faction::relations()` for Hakurei declares `Ally` for units of the same
      faction (default non-hostile within a faction).
- [ ] A scenario-designated ally (Reimu<->Marisa) is non-hostile regardless of
      faction default.
- [ ] Targeting resolver refuses to select a same-faction / allied unit as an
      attack target.
- [ ] In-process sim on skirmish: Reimu does NOT cast on Marisa at t1; both
      Hakurei units target the Cirnos.
- [ ] Playtest harness skirmish: Mountain win rate drops below 100% (skill, not
      artifact).

## References

- Beat sheet: `C:/Users/shika/beat-sheet.txt` (t1 Reimu opens on Marisa; t53
  DEATH e1)
- Dossier: `C:/Users/shika/hakurei-dossier-it4final.md` (Mountain 100% skirmish)
- Engine notes: `hakurei-engine-notes.md` (Faction relations quirk: only
  Forest<->Mountain declare Rival; Hakurei declares nothing)
