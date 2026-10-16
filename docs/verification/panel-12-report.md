# Cycle-12 Adversarial Panel Report (RE-SCORE + EPIC-GATE)

Build: `main @ dc9c7ac`. Dossier: C:/tmp/pt/dossier_12.md.

## Scores — third consecutive verification-based panel

| Lens                      | C10 | C11 | C12     | Verification highlights                                                                               |
| ------------------------- | --- | --- | ------- | ----------------------------------------------------------------------------------------------------- |
| Casual/MMO progression    | 7   | 8   | **9**   | Curve unification: unlock cadence ~24 battles → ~6 at casual 2W:1L                                    |
| Touhou tactics purist     | 5   | 7   | **7.5** | Phase table real (per-`fired` lookup), pressing is a distinct behavior; one-stance wounded not closed |
| Domain-lore/genre-veteran | 7   | 7   | **7**   | #299/#301 confirmed at file:line; idle% re-metrication demanded                                       |

Mean: **7.83** (C9 7.7 → C10 6.3 → C11 7.3 → C12 7.83 — highest ever).

## EPIC-GATE VERDICT: OPEN — unanimous

All three critics independently voted to open the content buildout. Synthesized
order:

1. **Instrumentation fix (S, parallel)**: retire flat gate idle% — re-metricate
   via #282 `idle_ap_turns` per real-client traces. The 25% flat number measures
   the harness's one-command-per-tick ceiling, not the game; every epic gate
   would regress against a baseline we can't interpret.
2. **#184 leveling depth** (casual pick): curve unified but stalls past L3 —
   grant tail 16-31 XP vs 600/1000/1500 thresholds; #183/#185 are downstream
   consumers.
3. **#172 displacement/glyphs** (purist pick): composes with the existing
   band/stance substrate at lowest effort, and is the only candidate that
   structurally attacks the residual 58% one-stance occupancy.
4. **#178 accounts residual** (veteran pick): #286 already shipped the spine;
   guilds/ market/achievements hang off persistent identities. #183 items → #185
   economy follow; #182 anti-cheat lands before the market carries real value.

## Cycle-11 fix verification (all confirmed)

- #293 curve: `threshold(n) = 100*(n-1)*n/2`, L2@100/L3@300 verified; L3 reached
  in 5 consecutive wins / ~6 at casual cadence (dossier's "~4" was optimistic,
  same scale).
- #298 worst-offender: real but operationally thin — no phase/decision-node
  attribution (new p3 issue, observability).
- #299 budget growth: confirmed at sim.rs:33-41, regression-pinned 609-618.
- #301 negotiation: stamp + client one-time compare + banner, all at file:line.
- #300 phase table: real per-`fired` lookup (ai.rs:384-388) + distinct pressing
  behavior (ai.rs:115-126); but modulation lives only in the strafe tiebreak
  path, not the occupancy-determining cast/bank path — hence the 58% residual.
  "Wounded, not closed."

## New issues

- (filed with #295) modulation absent from dominant decision path (p1/M) —
  occupancy-determining turns must consult the band table.
- (to file) retire flat gate idle% → #282-counter-based metric (p2/S).
- (to file) postmortem attribution depth (p3/S, observability).

## Content buildout queue (post-gate)

## 184 → #172 → #178 residual → #183 → #185 → #182 → #186/#188/#189/#190 in panel

order.
