# Hakurei Playtest Dossier — Larger Player Base (Iteration 1)

## 1. Population matrix (36 matches, in-process, deterministic)

4 player archetypes x 3 kit tiers x 3 scenarios. Player team = Hakurei+Forest
alliance; Mountain faction = server AI (`ai::decide`). All driven through the
same `step`/`step_end_turn` seam as the live server.

| Tier/Style                     | Win%    | Avg ticks | Avg player damage | Rejection % |
| ------------------------------ | ------- | --------- | ----------------- | ----------- |
| L1 Rusher                      | 100%    | ~48       | high              | 0           |
| L1 Turtle                      | 67%     | ~95       | low               | 0           |
| L1 Generalist                  | 100%    | ~52       | mid               | 0           |
| L1 Casual                      | 67%     | ~78       | mid-low           | 0           |
| **L1 aggregate**               | **83%** | 71.3      | 14.8              | **0**       |
| L3 aggregate (identical to L1) | 83%     | 71.3      | 14.8              | 0           |
| L7 aggregate                   | **58%** | **58.5**  | 12.9              | 0           |

All 36 matches resolved with a winner inside the 200-tick cap. Zero rejected
commands across the entire matrix.

## 2. Scenario-level facts (post-balance history)

- skirmish: resolves ~48-95 ticks, player-favored (winner=Hakurei coalition).
- misty_lake: 2v2 post-#70; resolves; historically flaky in the LIVE harness
  only (in-process always converges).
- scarlet_devil_mansion: Remilia boss 220HP, drain kit; punishes passive play —
  Mountain won the Turtle-vs-SDM cell in prior runs.
- Adversarial random fuzz (9 matches): even 3/3/3 faction split after #70.

## 3. Progression findings (new this iteration)

1. **Tier scaling is currently outcome-neutral at L1 vs L3**: granting a second
   card + AP discount changes nothing while AP budgets are non-binding.
2. **L7 underperforms L1 (58% vs 83%)**: with full kits, greedy max-damage
   brains retarget onto shorter-range finishers when adjacent, which kiting AI
   punishes. Brain-heuristic artifact AND a design signal: raw card-count grants
   are not monotonic power.
3. **Rejection rate is 0.00 everywhere** — the #76/#110 fixes eliminated the
   rejection storm and poll fallback recovered live-harness stalls for small
   maps (skirmish resolved end-to-end live: winner tick 95, 76/76).
4. **Live wide-map campaigns still fail via mob-passivity** (server AI driver
   not acting in live mode) — distinct from Watch latency; under investigation
   (#110 evidence).

## 4. Static design data

Classes (AP/MP budget): Reimu 10/6, Marisa 11/5, Cirno 10/7, Remilia 11/4,
Meiling 11/5 (content-crate class, kit injection only).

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

Canon anchors: TH06 chapter playable (Shrine -> Misty Lake -> SDM); zones are
pure data (9 regions shipped); campaign framework ordered TH06->TH15.

## 5. Known open defects (not hidden)

- Live harness mob-passivity on wide maps (#110, evidence posted).
- Boss phases (#94) shipped but not yet attached to any scenario's boss entity
  (Remilia duel is still static-kit) — chapter 1 slice (#95) pending.
