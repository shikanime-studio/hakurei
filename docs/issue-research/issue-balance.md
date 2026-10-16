Critic-panel finding #4 (Tactician's "balance memo"). Two signals:

1. Remilia is strictly dominant: Fate Steal = 6 dmg + ≥3 heal on 2 AP at range 6
   — 4.5 effective damage/AP from off-screen, ~36 effective damage/turn on a 300
   HP body with 13 AP. No player kit answers range-6 drain; the earlier
   boss-drain stalemate suggests drain beats split DPS outright.
2. Faction Mountain won 100% of recorded matches this session (skirmish 72t, SDM
   46t, misty_lake no-result). Small sample, but three-for-three with a boss kit
   that outclasses everything is a smell.

## Acceptance criteria

- [ ] Drain efficiency no longer dominates: Fate Steal AP cost raised and/or
      drain ratio lowered so its effective dmg/AP ≤ the best player kit (3.33).
- [ ] Vampire Bite keeps its identity (melee burst drain) but its radius-1 AoE
      can no longer hit allies of the caster (aligns with freeze ally-immunity
      fix).
- [ ] Mountain sweep re-measured: across 10 scripted skirmish runs post-fix,
      Mountain win rate lands between 35% and 65%.
- [ ] SDM boss fight still resolves in favor of a competent attacker under the
      scripted policy at least 3 of 5 runs (boss remains threatening, not
      trivial).

## References

- character.rs remilia_spellcards(): Fate Steal 2AP r6 Drain(6); Vampire Bite
  5AP r1 rad1 Drain(10); budget (13, 4), HP 300
- Session campaign.json: wins_by_faction {"2": 2}, prior sessions identical
