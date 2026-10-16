# hakurei it4 — GENRE TACTICIAN Re-Score

## Context

it3 scored 7/10 on buggy harness data: the gate never attached boss phases (so
`phase_reach` was misreported as if the boss never crossed thresholds) and SDM
was miscounted as the player team (inflating SDM win telemetry). Both harness
bugs are now fixed. This re-score evaluates the corrected it4 dossier.

## 1. Was the it3 "outcome problem" a measurement artifact? Which points still stand?

**Largely an artifact — but not entirely.**

The it3 "outcome problem" was framed around the boss fight appearing unreachable
/ the game feeling unwinnable. Corrected data shows:

- `phase_reach=2` at **every tier** — the boss now crosses both phase thresholds
  consistently. The "boss phases never trigger" complaint was pure harness noise
  (gate bug), not a game defect.
- All **36/36** matches resolved. No hang, no unwinnable state.
- SDM win rate corrected to **50%** (was inflated by SDM being counted in the
  player pool). The direction was wrong but the scenario is still the weakest of
  the four — so "SDM is a difficulty outlier" survives; only the magnitude was
  an artifact.

**it3 points that still stand (real, not artifacts):**

- **Flat tier difficulty.** L1/L3/L7 all sit at **81.2%** win. Tiers shift
  _speed/margin_ (L7 ticks 66 vs L1 68; margin 35.4% vs 37.1%) but not
  _outcome_. "Progression doesn't change the result" is a genuine design signal,
  not a measurement error.
- **Scenario variance is real.** bamboo_forest at **75%** (3/12 losses) and SDM
  at **50%** are genuine difficulty spikes, independent of the harness bugs.
- **Casual stalemates.** Two passive-brain (Casual) cells ran **125–138 ticks**
  before resolving via sudden-death (#65). They resolve now, but the grind
  length is a real pacing / AI-closing deficiency, not an artifact.

## 2. Flat 81.2% tier line — real gap or intro-friendly acceptable?

**Real design gap. My bar:**

For an intro-friendly tactics game I accept generous early tiers, but I require
a _meaningful_ progression signal by the top tier:

- ≥15pp spread in win rate between L1 and L7, **or**
- ≥8pp margin compression (L7 noticeably skinnier), **or**
- clearly longer resolution (L7 should cost more ticks, signalling tougher
  fights).

it4 delivers **~0pp win-rate shift** (81.2% flat) and only **~1.7pp margin
shift** (35.4%→37.1%), with L7 actually _faster_ (66 vs 68 ticks). The tier
system is decorative — it changes cosmetics/speed, not challenge. That fails my
bar. A forgiving intro tier is fine; a top tier that is _identically_ winnable
and _marginally quicker_ is a missing difficulty arc.

## 3. Cited numbers, score, top fix, verdict

**Cited numbers:** 81.2% (flat L1/L3/L7 win), phase_reach=2 (all tiers), SDM 50%
(corrected), bamboo_forest 75% / 3-of-12 losses, L7 66 ticks vs L1 68, margin
35.4%→37.1%, Casual 125–138 ticks to sudden-death.

**Satisfaction:** **8/10** (up from it3's 7/10 — the bugs had understated
functionality; corrected data shows a sound core, with tuning gaps remaining).

**Top fix:** Introduce a real difficulty curve — make L7 (and mid tiers)
meaningfully harder via tighter boss-phase thresholds / scaled enemy stats so
win rate dips toward ~65% or margin compresses visibly; as secondary, tighten
the Casual AI's closing logic so games don't drift to 125–138-tick sudden-death
grinds (#65).

**One-sentence verdict:** With the harness bugs fixed, hakurei's core loop is
proven sound (phase_reach=2, 36/36 resolved, no unwinnable states), but the flat
81.2% tier line and 125–138-tick Casual stalemates expose a missing progression
curve and weak AI closing that keep it a notch below genre-credible.
