# Hakurei it3 — Playtester Advocate Review

**Role:** Playtester Advocate — no lore knowledge; judging felt experience only
(tension curve, pacing, decision richness, fairness, ending quality).
**Corpus:** 36 resolved matches. No mechanics invented; every judgment is drawn
from the reported telemetry only.

## Headline numbers

- Player win **81.2%**, flat across L1 / L3 / L7 (no progression effect).
- **2.0** lead changes per match (avg).
- **138-tick** cap stalls at **0-margin** (Turtle/Casual, intro scenarios).
- Boss **phase_reach 0** — Remilia's 3 wired phases never fire in play.
- Per-scenario win%: skirmish **100**, misty_lake **100**, SDM **50**,
  bamboo_forest **75** (3/12 losses).
- Avg match **71.4 ticks**; **12.2%** idle.

## 1. Pacing — static, with dead-end stalls

A flat **81.2%** win that does not move between L1, L3, and L7 means the
difficulty selector is cosmetic: climbing tiers changes nothing the player can
feel. That alone flattens the tension curve — there is no "now it's serious"
beat.

With only **2.0 lead changes per match** across ~71 ticks, the typical match is
a slow monotonic pull rather than a seesaw. The tension curve is a gentle slope,
not a spike-and-recover rhythm. Few swings means few "oh no / oh yes" moments.

Worst case: Turtle/Casual archetypes grind to the **138-tick cap at 0 margin**
in intro scenarios — matches that never resolve. A 0-margin cap-out is the
opposite of a satisfying finish: you invest the full clock and get a
draw-feeling non-ending. Combined with **12.2% idle**, stretches of these
matches are genuinely nothing-happening.

**Verdict on pacing:** mostly static, with a hard-boring tail.

## 2. Fairness — non-monotonic and reads as arbitrary

The per-scenario spread (100 / 100 / 50 / 75) is **non-monotonic** — intro
scenarios are trivially winnable, then a mid scenario drops to a coin-flip
**50%** and another to **75%**. There is no difficulty gradient a player can
learn or respect.

A **50%** win at SDM sitting next to **100%** at skirmish/misty_lake is a cliff,
not a ramp; a player breezing the first two then flipping a coin at the third
will read it as unfair/arbitrary, not as earned challenge. The dossier notes
bamboo_forest was tuned 100→0→75 — that whiplash is invisible to the player, but
the _result_ (a 75% "hard" scenario with 3/12 losses beside 100% intros) still
feels uncalibrated rather than deliberately hard.

Note: 3/12 losses on a labeled-hard scenario is not inherently unfair — variance
is fine. What reads unfair is the _absence of a smooth curve_ around it.

## 3. Ending quality — the climax does not land

Remilia is wired with **3 phases** but **phase_reach 0**: in play the boss fight
is a single stat-check. The designed escalation — the thing that should make the
ending feel like a climax — is dead code in actual play. The match ends, but it
does not _peak_. For "ending quality" this is the single biggest miss: the most
memorable beat of the run is the one that was built and then never shown.

## 4. Cited numbers (≥2)

- **81.2%** flat win across tiers (no progression effect).
- **2.0** lead changes/match (static tension).
- **138-tick / 0-margin** stalls (non-endings).
- **phase_reach 0** (boss escalation never triggers).
- **50%** SDM vs **100%** intros (fairness cliff).

## 5. Score, fix, verdict

- **Satisfaction: 4/10.** Matches resolve and winning feels good, but the
  tension curve is flat, intro stalls are actively dead, fairness is
  non-monotonic, and the boss climax never escalates.
- **Highest-leverage fix:** activate Remilia's already-wired 3 phases so
  **phase_reach** actually triggers — a zero-new-mechanics change that turns the
  stat-check boss into a real escalating climax (the most memorable beat of the
  run). Secondary: cap the 138-tick 0-margin stalls with a decisive-resolution
  pressure so intro matches end.
- **One-sentence verdict:** It3 resolves cleanly and lets you win, but a flat
  81.2% with only 2 lead changes per match, non-monotonic fairness, and a boss
  that never escalates makes the run feel static and its climax hollow.

## Scripted-archetype boredom vs human-player boredom (flag)

- The **138-tick 0-margin stalls** are likely a scripted-archetype artifact:
  Turtle/Casual scripts "play safe" and never force a kill, so they cap out. A
  human in a casual mood might also stall — but is more likely to either push
  for a win or quit in frustration, so real human boredom/abandonment may be
  _higher_ than the data implies (scripts don't rage-quit).
- The **flat 81.2% with 2.0 lead changes** may be partly determinism: scripted
  opponents are consistent, producing few swings. A human field would inject
  variance — likely _more_ lead changes (swingier, maybe more fun) but also
  possibly a different win% and more frustrating coin-flips at SDM. So "static"
  could be overstated for humans, while "arbitrary at SDM" could be
  _understated_ for humans who feel the 50% cliff personally.
- Tiers feeling cosmetic (L1 = L3 = L7) is felt more sharply by humans, who
  _expect_ progression and feel cheated; scripts don't carry that expectation.
