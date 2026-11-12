## L7 Gate Failure — Panel Decision Required

> **ERRATUM (2026-11-12, iteration 43 — issue #418):** the failure record below is
> FALSIFIED. The live gate on the same code measures GATE PASS, L1 100.0 -> L3 87.5 ->
> L7 81.2, NPW 5/48 — byte-identical to the it41 baseline from the same day. Root
> cause: the run used a corrupted, temp-pruned build cache. The "joint re-baseline"
> panel decision queued from this page is CANCELLED; the real, still-panel-gated
> design lever is #331 decision-shape redesign (unchanged from it40). Text preserved
> for the trail.

**Run:** 2026-11-12  
**Gate:** 48/48 decisive, L1 68.8% → L3 31.3% → L7 0.0% (CATASTROPHIC)  
**NPW:** 27/48 (56.3%) — ABOVE BAND  
**ai_move:** 13.1/11.0/11.0 (flat across tiers)  

### What five panel sessions have established (it37-it41)

Every content-knob lever explored has been INERT. The ai_move% metric is structurally determined by the decision shape, not by tunable parameters. The binding lever is enemy-side MP budgets — generic bosses are statues (no MP budget), so they never reposition and never contest the mid-band.

### Current panel decision options (from it38 panel consensus)

1. **(a) Composite move+cast turns** — sim allows multi-command turns; server driver's one-action-then-EndTurn is the live turret  
2. **(b) Movement quota** — cap turns where boss does not move  
3. **(c) Re-scope #331** — keep cast-chain equilibrium + #144 stall budget as stability guard

### L7 gate failure root cause

The L7 0/16 NPC wins are caused by:

- Cast-chain equilibrium (ai_move flat) + boss mobility flatlines = one-sided auto-attack at every tier
- L7 boss HP bulk (180/230 SDM) + rising boss_casts (6.2→12.8) without a corresponding AI-movement response
- #356 Casual non-participation compounds: 4/4 L7 NPC wins means Casual loses in every scenario

### Options for this iteration

**Option A (joint re-baseline + reland):** Move+cast composite (feat/boss-move-cast-composite branch) + L3 sig band re-baseline. The composite was already implemented and falsified by gate in it39 — must be retried with the it40 structural fix (L3 band decision + SDM/Casual losable cells redesign). Highest risk, potentially largest lift.

**Option B (new panel slice):** A fresh critic panel focused solely on L3 sig band + SDM/Casual structural redesign, before any composite implementation. This avoids committing a potentially wrong composite to main.

**Option C (pick up #356 Casual lever):** The advocate's highest-priority player complaint. But panel avg is 5.0/10 and L7 is broken — NOT a new defect priority when the game can't pass the gate at L7.

### My recommendation

**Option B** for this iteration: file a new issue capturing the joint panel decision (L3 sig band re-baseline + SDM/Casual structural redesign) and queue it as the it42 target. No implementation this run — the panel is due for a design decision before any code lands.
