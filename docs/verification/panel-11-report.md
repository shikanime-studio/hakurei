# Cycle-11 Adversarial Panel Report (re-score cycle)

Build: `main @ fbd0bee`. Dossier: C:/tmp/pt/dossier_11.md. Report:
docs/verification/panel-11-report.md. Fresh gate: 48/48 decisive, 0 stalls, win
rates in bounds, ARCHETYPE DIVERGENCE 12/12, progression curve now monotone
declining L1 87.5% → L3 68.8% → L7 62.5%.

## Scores — every lens verified the Cycle-10 fixes in source before scoring

| Lens                      | C10 | C11   | Verification highlights                                                         |
| ------------------------- | --- | ----- | ------------------------------------------------------------------------------- |
| Casual/MMO progression    | 7   | **8** | #216/#282/#289/#288 all verified fixed; grind feel now right                    |
| Touhou tactics purist     | 5   | **7** | Double-hold real, GATE 5 hard-fails convergence (re-ran gate independently)     |
| Domain-lore/genre-veteran | 7   | **7** | #289 table recomputed independently (matches exactly); transport guard verified |

Mean: 7.3 (Cycle-10 mean 6.3, Cycle-9 mean 7.7). The +1.0 jump is entirely
attributable to verified fixes, not re-opining: each critic re-derived the
evidence from source and their own gate run.

## Fix verification (all confirmed in source)

- #216 persistence: rehydrate + plays upsert + watcher mirror (sheet.rs,
  world_impl.rs)
- #282 postmortem: counters exclude frozen turns — "real wasted action economy,
  not frozen skips the player couldn't prevent"
- #289 draw: independent recompute of the r0-8 table matches the promised
  22/16/15 exactly
- #288 copy: "restart the server" string gone
- #285 double-hold: real, HP-gated, kiting present in both branches; GATE 5
  hard-fails convergence

## New findings (3 issues filed)

1. **#295 boss-ai one-stance meta worsening at endgame** (p2/M) — mid-band +20
   is hard-coded; stance-caused transitions tripled to 15% at L7, mid-band
   occupancy 57%, frozen idle 11.6%. Direction: tier/HP-modulated stance
   preference, phase-varying bands.
2. **#296 idle-AP pacing defect unchanged** (p2/M) — 24-25% idle all tiers; AP
   budget 7 under-funds tier-3 kits; L7 tier kit adds slots but no budget.
   Direction: budget raise or 1-AP utility sinks; pair with freeze-duration
   retune.
3. **#294 postmortem should name worst idle offender** (p3/S) — team aggregate
   doesn't localize the lesson to a unit.

## Purist's strategic guidance (accepted)

- Turtle L3 4/4 at n=4: do NOT move the hold-frequency lever yet — the 50%
  experiment produced 200-tick stalls once. Widen the sample first.
- Progression curve improvement is real but the L3→L7 step (6.3 pts) is shallow
  vs L1→L3 (18.7 pts), and part of L7 difficulty is bought with frozen-idle
  rather than boss threat — that is finding #296, not a separate tuning pass.

## Re-ranked backlog (post-panel)

1. #296 idle-AP economy retune (p2/M) — biggest remaining feel defect,
   instrumentation now exposes it every battle
2. #295 boss stance modulation (p2/M)
3. #208 version negotiation (p2/M) — blocks safe client rollouts (#209/#207
   depend on it)
4. #209/#207 client artifacts (p2/L)
5. #294 worst-idle line (p3/S)
6. #253 spectator feed, #275/#274 ADRs
7. #184-#190 MMO epics (p3/XL) — gated on panel re-score after 1-2

## External

GitHub repo billing still failing (CI dead since 08-26) — all verification via
local gates.
