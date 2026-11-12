# ERRATUM (2026-11-12, iteration 43 — issue #418)

**Every number below the erratum banner is FALSIFIED.** The live gate run on the same
code (main 788564f; only nix-file changes since it41's green run the same day) measures:

```text
GATE PASS: 48 matches, 48 decisive, 0 tick-cap draws (#144)
PROGRESSION CURVE: L1 100.0% -> L3 87.5% -> L7 81.2%   (monotone, in-band)
NPW: 5/48 | session outliers 6 warn / 0 fail
per-tier: L1 100.0 | L3 87.5 | L7 81.2 (phase_reach 2/3/4, boss_casts 3.9/6.0/9.9)
```

Byte-identical to the it41 baseline recorded the same day. The record below was read
off a gate run against `CARGO_TARGET_DIR` under `AppData/Local/Temp`, which an external
temp-pruner had corrupted (52 of 60 build-script `out/` dirs emptied). The doc also
contradicts itself: the headline claims 0/16 player wins while the per-scenario
breakdown claims 0/4 NPC wins per scenario (= player won 16/16). The "joint
re-baseline + SDM/Casual redesign" panel decision queued on this record is CANCELLED —
it was premised on a failure that does not exist. The still-open, panel-gated design
lever is unchanged from it40: #331 decision-shape redesign. Original text preserved
below for the trail.

---

## Problem

L7 gate fails completely: 0/16 player wins in the 2026-11-12 gate run. Every L7 archetype loses to NPC teams across all four scenarios. The progression curve drops from L1 68.8% to L3 31.3% to L7 0.0%.

## Gate Telemetry (2026-11-12)

```text
L1 win%:  68.8% (11/16)  — marginal, 5 NPC wins across archetypes
L3 win%:  31.3% (5/16)  — well below [50,85] band
L7 win%:   0.0% (0/16)  — CATASTROPHIC, below [20,70] band
```

Per-scenario L7 breakdown:

- skirmish/L7: 0/4 NPC wins
- misty_lake/L7: 0/4 NPC wins
- scarlet_devil_mansion/L7: 0/4 NPC wins
- bamboo_forest/L7: 0/4 NPC wins

Supporting metrics:

- NPW: 27/48 (56.3%) — above [0,20] band
- idle <10t: 0/48 (0%) — all matches resolved meaningfully
- ai_move flat 13.1/11.0/11.0 across L1/L3/L7 — no difficulty scaling
- boss_casts rising 6.2-12.8 — tripled output but win% collapsed

## Root Cause

Five consecutive panel sessions (it37-it41) established:

1. Content-knob levers (MP budgets, stale thresholds, opener caps, cast chains, band floors) are all INERT — ai_move% is structurally determined by the decision shape
2. Enemy-side MP budgets are the binding lever: generic bosses are statues (no MP budget), never move, never contest mid-band
3. L7 NPC-win sweep is NOT a single tuning knob failure — cast-chain equilibrium + boss mobility flatlines combine to make every L7 match a one-sided auto-attack

## Fix Class

Panel-gated: decision-shape redesign (composite move+cast turns, movement quota, or graded attrition verdicts) — see #331.

## Evidence

- it38 probe A/B: generic-boss MP budget coupling + stale threshold 2-1, both BYTE-IDENTICAL to baseline (inert)
- it37: plan_turn composite FALSIFIED by gate (opener cap caps AP, not casts)
- it39: plan_turn drift-after — NEW tick-cap stalls L3/L7
- #356 Casual damage participation (4/4 NPC-win L7) — different lever, needs own panel

## Related

- #331: panel-gated boss mobility redesign
- #356: Casual damage participation (separate panel decision)
- #295: mid-band stance convergence
