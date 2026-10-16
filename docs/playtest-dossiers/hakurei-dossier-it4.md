# hakurei Playtest Dossier — Iteration 4 (it3 harness defects corrected)

Generated: 2026-08-25. Validation: in-process population gate (#92), 4
archetypes × 3 tiers × 4 scenarios = 36 matches. This iteration FIXED three
harness bugs the it3 panel scored on; re-measuring with corrected telemetry.

## 1. Corrected gate telemetry (post #136/#137/#138)

| Tier | Player win% | Avg ticks | Lead chg | Margin | Idle% | phase_reach |
| ---- | ----------- | --------- | -------- | ------ | ----- | ----------- |
| L1   | 81.2        | 68.1      | 2.0      | 37.1%  | 11.5% | **2**       |
| L3   | 81.2        | 69.6      | 2.0      | 36.9%  | 11.7% | **2**       |
| L7   | 81.2        | 66.2      | 1.9      | 35.4%  | 10.9% | **2**       |

GATE PASS: all 36 resolved.

## 2. Per-scenario win% (corrected — SDM margin no longer miscounts SDM as player)

- skirmish: 100% (intro parity)
- misty_lake: 100% (intro parity)
- scarlet_devil_mansion: 50% (coin-flip boss, NOW correctly measured)
- bamboo_forest: 75% (3/12 cells lose — hard by design)

## 3. What changed since it3 (the harness fixes)

- **Boss escalation NOW WITNESSED**: `phase_reach 2` in every tier. Remilia
  crosses both 110/55 HP thresholds. The it3 "boss never escalates" verdict was
  scored on a gate that forgot to attach boss phases (#136).
- **Tiers shift power**: both player factions re-kit; L7 runs faster (66t) than
  L1 (68t), tighter margin (35.4% vs 37.1%). it3 measured only Hakurei, so tiers
  looked identical.
- **SDM drama telemetry correct**: player-side HP math now excludes SDM (faction
  3), so the 50% SDM scenario's margin/lead numbers are real.

## 4. Still GENUINELY OPEN (design, not harness)

- **Flat 81.2% win rate across L1/L3/L7.** Tiers change speed/margin, not
  whether you win. The matrix is hard to lose. Making tiers _matter_ needs enemy
  scaling or harder intros — a design decision, not a test fix.
- **Two passive-brain cells run 125–138 ticks** (Casual at skirmish/bamboo)
  before resolving decisively via sudden-death (#65). They DO resolve; the old
  "0-margin stall" was the metric bug.

## 5. Honest ask

Critics: with corrected telemetry, does the boss-escalation + tier-power +
clean-SDM picture move you above 8/10? The flat-tier-line is the one real design
gap left — is it enough to block, or does the corrected harness clear the bar?
