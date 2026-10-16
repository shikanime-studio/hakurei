## Problem

The SDM scenario resolves at ~58% player win with Remilia (300 HP, drain kit) —
a coin-flip stat-check, not a spellcard fight. Remilia's actual identity (Spear
of Gungnir, manipulation of fate/fortune) is unexpressed. `phase_reach` climbs
L1=2->L3=3->L7=4 (#141/#159) but each tier is just "survive longer" — no
mechanic rewards positioning or AP/MP puzzle-solving. Touhou Lore (#3) and Dofus
Tactician (#6) both flag the boss as a dignity-stripped dice roll.

## Acceptance

- [ ] Remilia's kit expresses >=1 signature spellcard (e.g. ranged Spear line,
      or a fate/fortune buff/debuff) beyond flat drain.
- [ ] SDM win-rate band tightens toward a skill-expressive midpoint (target
      45-65%) with variance driven by player decisions, not RNG.
- [ ] Playtest harness SDM: win rate within a tighter band and `phase_reach`
      correlates with player action count, not just survival time.
- [ ] Keep the `phase_reach` climb (L1<L3<L7) — do not regress #141/#159.

## References

- Dossier: `C:/Users/shika/hakurei-dossier-2026-08-25.md` (SDM ~58% player win;
  phase_reach L1=2->L3=3->L7=4)
- Engine notes: `hakurei-engine-notes.md` (Remilia 300 HP drain kit; boss
  sustain ceiling untested post-#57)
