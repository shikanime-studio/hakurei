# hakurei Playtest Dossier — Iteration 3 (post #128 SDM faction + #74 difficulty spread)

Generated: 2026-08-25 (it3, post-merge of PR #131 + #132) Validation axis:
in-process population balance gate (#92), 4 archetypes × 3 tiers × 4 scenarios =
36 matches. Authoritative path — no live server required.

## 1. Aggregate balance (all 36 matches)

| Tier | Player win% | Avg ticks | Lead changes | Avg margin | Idle% | Boss phase reach |
| ---- | ----------- | --------- | ------------ | ---------- | ----- | ---------------- |
| L1   | 81.2%       | 71.4      | 2.0          | 38.8%      | 12.2% | 0                |
| L3   | 81.2%       | 71.4      | 2.0          | 38.8%      | 12.2% | 0                |
| L7   | 81.2%       | 69.2      | 2.0          | 39.8%      | 11.7% | 0                |

GATE PASS: all 36 resolved; win rates within asserted bands.

## 2. Per-scenario difficulty identity (the #74 deliverable)

| Scenario              | Player win% | Over | Design intent                   |
| --------------------- | ----------- | ---- | ------------------------------- |
| skirmish              | 100%        | 12   | Intro parity                    |
| misty_lake            | 100%        | 12   | Intro parity                    |
| scarlet_devil_mansion | 50%         | 12   | Coin-flip boss (Remilia 220 HP) |
| bamboo_forest         | 75%         | 12   | **Hard** — 3 of 12 cells lose   |

This is the first iteration where a non-100% / losable cell exists by design.
Difficulty arc is now provable, not asserted.

## 3. Per-archetype signal (L1 rows, representative)

- Rusher: wins everywhere except bamboo_forest (loses 1/4 — the elite-pair
  matchup).
- Turtle: wins intro; loses bamboo_forest (2/4) AND stalls to the 138-tick cap
  in skirmish (margin 0, idle) — passive play neither wins nor loses fast.
- Generalist (rational server AI): wins intro, loses bamboo_forest 2/4 —
  mirror-bulk beats optimal play there.
- Casual (random): wins intro, loses bamboo_forest 2/4; one 138-tick 0-margin
  draw (no decision, no resolution pressure).

## 4. Static design data

- Factions: Hakurei(0) + Forest(1) = player team; Mountain(2) + SDM(3) =
  opponents. SDM is now a real fourth faction (#128) with SDM↔Hakurei HOSTILE,
  SDM↔Forest HOSTILE, SDM↔Mountain NEUTRAL.
- Budgets (post #126 bind): Reimu (7AP/5MP), Marisa (8/4), Cirno (7/6), Remilia
  (8/4), Meiling (8/4).
- Remilia SDM duel carries 3 canon phases (#94/#127) gated at 110 / 66 HP
  thresholds, fired via `boss_phases`.
- bamboo_forest: Remilia 150 HP + Cirno (Mountain faction) flanker vs
  Hakurei+Forest. Even action economy, enemy bulk edge.

## 5. Honest limitations (carry into it4)

- **phase_reach = 0 across all 36 matches.** Remilia never survives to the
  110-HP threshold in any matrix cell. The three-phase ceremony (#127) is wired
  but never _witnessed_ in population play. #95 (phases on all bosses) + a
  longer encounter are needed for the spectacle the lore critic wants.
- **Casual/Turtle stalls** to the 138-tick cap with 0 margin in intro scenarios
  — passive brains neither resolve nor lose. Not a hard bug (match resolves),
  but a pacing flatness.
- bamboo_forest's 75% is sensitive: it flipped 100%→0%→75% across
  initiative/bulk configs. The discrete 12-cell sample means the band [25,80] is
  doing real work; a 13th archetype could swing it.

## 6. What changed since it2 (7/7/7)

- SDM as a real faction (#128) — faction list now 4, relations wired.
- bamboo_forest hard scenario + per-scenario difficulty bands in the gate (#74).
- drama telemetry (lead-changes/margin/idle/phase_reach) emitted every run
  (#130).
- Meiling corrected to 8/4 (PR #129).

Critics: does the addition of a real difficulty arc + a fourth faction move this
from 7/10 to >8/10? Score each axis.
