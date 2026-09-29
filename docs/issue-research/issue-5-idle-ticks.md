## Problem

The population gate reports idle (zero-action) ticks of 14.3%-18.6% per tier —
~1 in 6 ticks nobody acts, independent of the freeze loop. This signals some
kits have nothing worth spending AP/MP on, or costs don't pressure action. The
Playtester Advocate ranks the "present but powerless" idle state as the human
player's worst experience, distinct from bot boredom.

## Acceptance

- [ ] In-process gate: idle-tick fraction per tier drops below 10%.
- [ ] Identify and fix at least the worst-contributing kit (low AP/MP pressure
      or no worthwhile action).
- [ ] Playtest harness on the worst scenario: idle fraction < 10% sustained.

## References

- Dossier: `C:/Users/shika/hakurei-dossier-2026-08-25.md` (Idle 14.3%-18.6% per
  tier)
- Dossier: `C:/Users/shika/hakurei-dossier-it4final.md` (2 intro cells 125-138t
  passive-brain resolve via sudden-death)
