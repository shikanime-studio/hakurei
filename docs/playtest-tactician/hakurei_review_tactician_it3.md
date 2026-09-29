# Critic Review 3/3 — Genre-Veteran Tactician (AP/MP economy lens), Iteration 3

Scope: `hakurei-dossier-it3.md` (post #128 SDM faction + #74 difficulty spread),
delta against my it1 (5/10) and it2 (7/10) reviews. The dossier's own question —
does the real difficulty arc + fourth faction move this from 7/10 to >8/10? — is
answered explicitly below: **no, it holds at 7/10**, and here is the
receipts-level why.

## 1. AP/MP economy — the bind finally landed, but the game never asks the question

The #126 bind is the single biggest it3 win and it directly answers it2's #1 fix
("make budgets bind"). Meiling is corrected to **8/4** (PR #129, killing the
11/5 exception I flagged twice), and the kit-total-vs-turn-budget now bites:
**Meiling's 9 kit-AP > 8 turn-AP** means she _cannot_ cast her whole bar in one
turn — a genuine forced cast-vs-cast choice, exactly the it2 "kit ~120–140% of
budget" shape. That is the resource finally working where it matters.

The **8/4 Remilia vs 7/5 Reimu** asymmetry is a _correctly shaped_ design axis:
both sum to 12 stat points, so it is a clean 1-AP-for-1-MP trade. In Dofus terms
AP = actions (commit/output), MP = reposition (kite/LoS/dodge). Remilia is the
commit-and-burst bruiser; Reimu is the positioning/kiting controller who can
re-frame the fight by 5 cells/turn. That is a real tactical identity split, not
a stat typo. Credit where due — this is the right instinct and it is wired.

**But the asymmetry and the bind are never exercised.** `phase_reach = 0` across
all 36 matches means Remilia (the 8/4 boss carrying the 3-phase ceremony at
110/66 HP) _never survives to fire a single phase_ — she dies before the 110-HP
gate in every matrix cell. So the 1-AP-for-1-MP trade that is supposed to define
the duel is stress-tested by literally zero encounters. The economy has correct
_shape_ and now correct _bind_, but the outcome layer that would make the player
_feel_ the decision is dead. A resource you can't reach the interesting part of
is barely better than an inert one.

And the bind still isn't _tiered_: L1/L3/L7 all sit at **81.2%** with L1≡L3
identical on ticks (71.4) and margin (38.8%). it2's acceptance criterion —
"verify L3 ≠ L1" — still reads **L3 == L1**. Higher tiers grant more cards/HP
but move win% by zero, so the bind creates a per-turn choice yet progression
still can't mean anything. The throttle is no longer loose, but the car is still
held by the handbrake of a beatable/short fight.

## 2. Difficulty spread — a real arc, but shallow, player-favored, and fragile

The #74 deliverable is genuinely new and valuable: **skirmish 100% / misty_lake
100% / scarlet_devil_mansion 50% / bamboo_forest 75%** is the first _provable_
losable cell in the project. That is a real step up from it2's asserted bands.

But read as a ladder, 100/100/50/75 is **not a healthy gradient — it's a binary
with a cliff**. Two freebie intros (100/100) then an abrupt drop to a coin-flip
(50%) and a hard cell (75%). There is no ramp; the player hits a wall at SDM.
And the **81.2% aggregate** is heavily player-favored: 3 of 4 scenarios sit at
≥75% and all three tiers are flat at 81.2%, so the only cells that ever push
back are SDM (50%) and bamboo (75%). "Difficulty arc" is real but **two free,
one coin-flip, one hard** is a shallow arc, not a curve.

**bamboo_forest's fragility is the loudest balance signal in the dossier.** It
flipped **100% → 0% → 75%** across initiative/bulk configs. A scenario whose
outcome inverts with bulk tuning is on a knife-edge, not robustly balanced — the
3/12 losses are "hard" in a tolerable sense, but the sensitivity means the
difficulty is _config-dependent_ rather than _structurally sound_. A 13th
archetype could swing the band. This is exactly the kind of cell that needs a
wider net or a de-tuned bulk edge before it can be called settled.

## 3. Stall states — 138-tick, 0-margin dead games are a pacing red flag

Turtle and Casual stall **to the 138-tick cap with 0 margin** in intro
scenarios. That is a degenerate equilibrium made explicit: passive brains
neither win nor lose, so the match resolves only because the hard cap forces it.
With aggregate **idle 12.2%**, a meaningful slice of games are simply dead — a
human would quit around tick 40 of a 138-tick nothing. This is the same stall
vector it1 named (freeze-chain tempo denial / passive pacing); it3 didn't invent
it, it _quantified_ it as a 0-margin draw-state leak. Passive play is currently
**costless** — there is no resolution pressure forcing a decision before the
cap. In a tactics game, hitting the cap at 0 margin means the design isn't
applying pressure; it's waiting out the clock.

## 4. phase_reach = 0 — the boss spectacle is dead content

Tying it together: avg **71.4 ticks** (L1/L3) against a 138-tick cap means
fights end at just over half the clock, and Remilia dies before her 110-HP phase
gate every time. So the #94/#127 three-phase ceremony — the exact spectacle the
lore critic wants — is wired but **never witnessed in 36 matches of population
play**. High-level difficulty (phase escalation) is therefore never exercised,
which is also _why_ the tier curve stays flat: there is no late-game pressure
for tiers to differentiate against. Phase reach, tier meaning, and stall
resolution are three symptoms of one root cause — the encounter is too short and
too forgiving to ever reach the interesting part.

## 5. Numbers cited (≥2, as required)

- **81.2%** player win — flat across L1, L3, _and_ L7 (progression inert).
- **138-tick** cap hit with **0 margin** by Turtle/Casual (degenerate stall).
- **50%** (SDM) and **75%** (bamboo, 3/12 lost) — the only cells that push back.
- **0** boss phase reach across all 36 matches (phase-2 spectacle never fires).
- **71.4** avg ticks vs 138 cap — fights end at ~52% of the clock.
- **9 > 8** Meiling kit-AP vs turn-AP — the intended bind that finally landed.
- **7/5 vs 8/4** — the Reimu/Remilia 1-AP-for-1-MP asymmetry (both sum to 12).

## 6. Scorecard vs prior iterations

| Axis                           | it1           | it2             | it3                                  |
| ------------------------------ | ------------- | --------------- | ------------------------------------ |
| Budget binds (per-turn choice) | No (10–11 AP) | Half (L7 fixed) | **Yes (Meiling 9>8, all tightened)** |
| Tier curve (L3≠L1)             | Flat          | Flat            | **Still flat (81.2% all tiers)**     |
| Phase escalation witnessed     | n/a           | Unanswered      | **0 / 36 — still dead**              |
| Real losable cell              | No            | No              | **Yes (bamboo 75%, SDM 50%)**        |
| Stall / 0-margin draws         | Structural    | Structural      | **Quantified (138t, 0 margin)**      |
| Faction depth                  | 2             | 2               | **4 (SDM real, #128)**               |

Net: the _resource_ problem that defined it1/it2 is largely solved; the
_outcome_ problem (tiers mean nothing, phases never fire, stalls sit at the cap)
is unchanged.

## SCORE: 7/10

TOP FIX: Make the boss survive to phase 2 by extending encounter length — raise
Remilia/SDM HP thresholds (or trim burst) so fights run past the 110-HP gate and
toward the 138-tick cap, add a sudden-death/objective resolution so 0-margin
stalls can't sit at the cap, then verify `phase_reach > 0` **and** L1 ≠ L3. One
knob (encounter length + resolution pressure) simultaneously fires dead phase-2
spectacle, breaks the flat 81.2% tier line, and eliminates the 138-tick stall in
a single pass — until the fight lasts long enough to _reach_ the interesting
decisions, no amount of budget or faction tuning will make the player feel them.

VERDICT: Hakurei it3 finally gives the AP/MP economy real teeth — Meiling's 8/4
bind and the 7/5-vs-8/4 asymmetry are correctly shaped and the SDM faction +
bamboo hard cell make difficulty _provable_ — but the game still never asks the
question: a flat 81.2% across all three tiers, a boss that never reaches phase 2
(phase_reach = 0), and Turtle/Casual stalling to the 138-tick cap at 0 margin
mean the difficulty arc, escalation spectacle, and resolution pressure are all
dead weight the player never feels.
