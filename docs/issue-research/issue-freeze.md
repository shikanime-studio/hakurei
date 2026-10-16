Critic-panel finding #1 (Dofus Tactician 4/10, Playtester Advocate 3/10 — both
rank freeze #1). Perfect Freeze (4 AP, radius 1) applies `Frozen` to every
entity in the AoE **including the caster and the caster's allies**, and freeze
expires only on the frozen unit's own next turn (`step_end_turn`, sim.rs
~119-141: status cleared when the unit's turn starts, granting it a dead
ap=0/mp=0 slot instead of skipping).

With two Cirnos, holders alternate: e2 locks at t21, e3 thaws first (t22) and
simply recasts at t26. Observed result in skirmish: 30 of 72 ticks (~42%) were
global standstill; the Playtester Advocate quit at the second wave. The
Tactician's math: 8 AP spent strips ~20 enemy AP per cycle — uncapped,
unresisted AP denial with mandatory friendly fire.

## Acceptance criteria

- [ ] `SpellEffect::Freeze` never applies to the caster.
- [ ] `Freeze` never applies to entities sharing the caster's faction.
- [ ] A frozen entity loses its action but its turn is fast-forwarded: no
      TurnStarted-with-ap=0/mp=0 dead slots in the event stream for frozen
      units.
- [ ] Freeze cannot chain-lock: after any single cast, at most one full round of
      frozen units exists (no holder can recast while frozen themselves).
- [ ] Playtest harness on skirmish: zero-damage tick fraction drops below 10%
      across a scripted run.

## References

- Event capture: C:/Users/shika/events-full.json (t21-t51 double lock)
- Beat sheet: C:/Users/shika/beat-sheet.txt
- sim.rs step_end_turn expiry logic and Freeze application arm
