# Hakurei Playtest Dossier — Larger Player Base (Iteration 2 preview)

## Change from iteration 1

This dossier is IDENTICAL to iteration 1 (see below) because the critic panel
findings from iteration 1 are still being consolidated. It will be regenerated
after fixes land. Included here so the loop's re-run has a baseline template.

## 1. Population matrix (36 matches, in-process, deterministic)

4 player archetypes x 3 kit tiers x 3 scenarios. Player team = Hakurei+Forest
alliance; Mountain faction = server AI (`ai::decide`).

| Tier/Style                     | Win%    | Avg ticks | Avg player damage | Rejection % |
| ------------------------------ | ------- | --------- | ----------------- | ----------- |
| L1 aggregate                   | 83%     | 71.3      | 14.8              | 0           |
| L3 aggregate (identical to L1) | 83%     | 71.3      | 14.8              | 0           |
| L7 aggregate                   | **58%** | **58.5**  | 12.9              | 0           |

All 36 matches resolved inside the 200-tick cap. Zero rejections.

## 2. Scenario-level facts

- skirmish: resolves ~48-95 ticks, player-favored.
- misty_lake: resolves; live-harness flake only (in-process always converges).
- scarlet_devil_mansion: Remilia 220HP drain boss; punishes passive play.
- Adversarial random fuzz (9 matches): even 3/3/3 faction split.

## 3. Progression findings (iteration-1 state)

1. Tier scaling outcome-neutral at L1 vs L3 while AP budgets non-binding.
2. L7 underperforms L1 (58% vs 83%): greedy max-damage brains retarget onto
   shorter-range finishers with full kits; kiting AI exploits this.
3. Rejection rate 0.00 across the matrix (#76/#110 fixes hold).
4. Live wide-map campaigns fail via mob-passivity (server AI driver, live only).

## 4. Static design data

Classes (AP/MP): Reimu 10/6, Marisa 11/5, Cirno 10/7, Remilia 11/4, Meiling
11/5.

Spellcards (name / AP / range / effect):

- Reimu: Dream Seal 3/4/Dmg10; Yin Orb 4/2/R1/Dmg8; Evil-Expelling
  3/1/Cross/Dmg12
- Marisa: Master Spark 5/6/Cross/Dmg15; Love Sign 3/3/Dmg9; Stars 3/4/R1/Dmg7
- Cirno: Perfect Freeze 5/3/R1/Freeze; Icicle Fall 3/5/Dmg8; Cold Sign
  2/2/Cross/Dmg6
- Remilia: Fate Steal 3/6/Drain4; Scarlet Needle 3/1/Dmg13; Vampire Bite
  5/1/R1/Drain6
- Meiling: Colorful Sign 3/1/Dmg11; Rain Dragon 4/4/R1/Dmg8; Jade Tower
  5/1/Cross/Dmg14

Canon anchors: TH06 chapter playable (Shrine -> Lake -> SDM); 9 zones shipped as
data; campaign framework ordered TH06->TH15.

## 5. Known open defects

- Live harness mob-passivity on wide maps (#110).
- Boss phases (#94) shipped but not attached to Remilia yet (#95 pending).
