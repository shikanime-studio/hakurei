# hakurei Playtest Dossier — 2026-08-25

## Build / Gate

- Repo: shikanime-studio/hakurei
- Commit under test: e508dbc (main) — PR #159 squash-merged this iteration
- Target: x86_64-pc-windows-gnu, in-process sim (authoritative path; live
  harness trips Windows timing races)
- Gate: `cargo test -p hakurei-core --test leveled_balance` (48-match leveled
  population matrix: 4 archetypes x 3 kit tiers x 4 scenarios)

## Live Gate Numbers (post-fix, this run)

- DECISIVE OUTCOMES: 48/48 matches resolved; 0 tick-cap draws.
- Per-tier player win rate: L1 87.5% | L3 81.2% | L7 75.0% (bounds [20,90]).
- BOSS PHASE_REACH BY TIER (SDM): L1 2 -> L3 3 -> L7 4 (PREVIOUSLY flat 2 at
  every tier).
- Per-tier phase_reach in gate summary: L1 2, L3 3, L7 4.
- PROGRESSION CURVE: L1 87.5% -> L7 75.0% (L7 <= L1 + 5% holds).
- GATE 4 (new): asserts boss phase_reach strictly increases with tier for SDM —
  PASS.
- Full hakurei-core + hakurei-content test suites: green (108 tests).

## Open Milestone Issues (v1.0 — Live Campaign Readiness)

- #141 boss escalation plateaus at phase_reach 2 across all tiers (HP-sponge
  scaling): RESOLVED this iteration via PR #159 (e508dbc). Now CLOSED.
- #110 playtest harness gRPC stall (mob-passivity): already CLOSED — live reruns
  possible.

## This iteration's target

- #141: make boss escalation scale with player tier (behaviour, not just HP
  bulk).
- Implemented: Remilia SDM phases climb 2->3->4 across L1/L3/L7; thresholds are
  fractions of post-scaling boss HP; extra tiers are damage-only to avoid the
  #144 attrition stalemate that lifesteal sustain reintroduced at L3.
- GATE 4 added to leveled_balance asserting the climb.

## Telemetry for critics (cite >=2)

- phase_reach: L1=2, L3=3, L7=4 (strict climb now).
- win rate: L1 87.5%, L3 81.2%, L7 75.0%.
- decisive 48/48; 0 stalls; progression L1->L7 = -12.5pp.
- SDM win-rate band [25,85] satisfied; per-tier win rates within [20,90].
