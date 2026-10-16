## Problem

Freeze clears on the frozen unit's own next `TurnStarted`, which grants
`ap=0/mp=0` (a dead slot, not a clean skip) — so a victim needs two
`TurnStarted`s to act. Two offset-initiative Cirnos alternate re-cast: `e2` at
`t21`, `e3` thaws first and re-freezes at `t27`, repeat `t41`->`t47`. The second
controller always covers the first's downtime, so the lock is infinite. ~30 of
72 ticks (~42%) are frozen air in skirmish. Confirmed in `sim.rs`
`step_end_turn` (~line 119): status cleared on the unit's own turn-start with
`ap=0/mp=0`.

This is the disqualifying defect per the Dofus Tactician (2/10) and the
top-leverage mechanical fix alongside the faction-relations bug.

## Acceptance

- [ ] Frozen unit's thaw turn grants its real AP/MP (clean skip), OR freeze
      duration is counter-based (N turns) rather than expiry-on-own-turn.
- [ ] Add per-target `just_thawed` immunity: a unit that thawed cannot be
      re-Frozen until its next real turn.
- [ ] In-process sim: a single Freeze application denies at most one round;
      chain-lock impossible.
- [ ] Playtest harness skirmish: zero-damage/frozen tick fraction < 10%.
- [ ] Beat sheet: no repeating FREEZE block across consecutive rounds.

## References

- Beat sheet: `C:/Users/shika/beat-sheet.txt` (t21->t27->t41->t47 alternating
  Cirno re-freeze)
- Engine notes: `hakurei-engine-notes.md` (Freeze = skip one turn via ap=0/mp=0
  dead slot on own turn-start)
- Related: `C:/Users/shika/issue-2-freeze-self-ally.md` (exclude caster/ally
  from hit-set)
