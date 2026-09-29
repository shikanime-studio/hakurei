## Symptom

Adversarial random-fuzz playtest (hakurei-playtest campaign --policy random)
over 3 runs × 3 scenarios = 9 matches: Mountain (faction 2) won 8/9.

| Scenario              | Mountain wins | Notes                           |
| --------------------- | ------------- | ------------------------------- |
| skirmish              | 2/3           | closest map, 1 upset to Hakurei |
| misty_lake            | 3/3           | wide map, 2v3                   |
| scarlet_devil_mansion | 3/3           | Remilia boss                    |

The #66 nerf (Fate Steal 2 to 3 AP / Drain 6 to 4; Remilia budget 13 to 11) did
not move the faction-level imbalance. This is the Dofus critic's "Mountain 100%
win rate" complaint, now quantified under fuzz.

## Root cause (stat audit)

- misty_lake is 2v3 (Hakurei+Forest vs 3 Cirnos): Mountain outnumbers the player
  team; raw body-count advantage under non-skilled play.
- Remilia sustain is still dominant: Vampire Bite = Drain(10) AoE + Fate Steal =
  Drain(4); boss HP 300. Two lifesteal cards mean she never loses a war of
  attrition.
- Cirno Freeze (turn-removal control, AP4/R3/AoeR1) is strong under random play:
  it deletes a player turn every cast while the player team has shorter ranges
  (Reimu max R4, Marisa R6 only on the AP5 Master Spark).

## Proposed fix direction

1. misty_lake: re-balance to 2v2 (drop to 2 Cirnos) OR add a 3rd player entity
   so the team count is even.
2. Remilia: Vampire Bite Drain(10) to Drain(6); boss HP 300 to 220.
3. Cirno: Freeze AP 4 to 5 to reduce control density (duration already capped at
   1 turn post-#63).

## Validation gate

Random-fuzz campaign: Mountain win rate below 60% across 3 runs, all scenarios
still resolve, no sim panics/rejections beyond expected fuzz noise.

Co-authored-by: Automata <automata@shikanime.studio>
