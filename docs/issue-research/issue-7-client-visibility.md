## Problem

The gRPC `World` snapshot already carries per-unit `ap`/`mp` and (after

# 162/#163/#164) relations + freeze state, but the Bevy client renders none of it

as _meaning_. A frozen dead-slot (`ap=0/mp=0`) is indistinguishable from a spent
turn; friend/foe is not perceivable; Perfect Freeze friendly-fire is
untelegraphed; kills land with no feedback. Accessibility/UX (2/10) and Game
Feel/Juice (2/10) both name this the dominant blind spot.

## Acceptance

- [ ] Frozen unit renders distinct from spent: ice tint + padlock + reason
      string (`Frozen by Perfect Freeze`) + turns-remaining counter.
- [ ] Every unit renders a relation tag (ALLY/ENEMY/NEUTRAL) sourced from the
      authoritative relations table, not the faction label.
- [ ] AoE/control casts telegraph their hit-set (including self/ally) before
      resolution.
- [ ] Kills / big swings show hitstop or impact feedback.
- [ ] Headless snapshot or UI check confirms status + relation fields populate
      and differ from spent state.

## References

- Beat sheet: `C:/Users/shika/beat-sheet.txt` (t22-t25 four ap=0/mp=0 dead
  slots; t21 self/ally freeze; t53 untelegraphed team-kill)
- Related: #162 (relations data), #163 (exclude allies from freeze), #164
  (freeze dead-slot)
