# Success Metrics (KPI) Catalog

> Every KPI named in `roadmap.md`, defined for measurement. Phases 1–4 are
> test-derived (measurable now). Phase 5 scale KPIs are defined but unmeasured
> until post-greybox.

## 1. Sim determinism

- **Definition:** identical `(seed, command)` → identical `(state, events)`.
- **Target:** 100% of property-test runs.
- **Measure:** `cargo test -p hakurei-core` property test (same seed → same
  state).
- **Source:** `hakurei-core/tests/` (issue #2).

## 2. Illegal-command rejection

- **Definition:** illegal command yields `Event::Rejected` + unchanged state.
- **Target:** 100% of illegal-command cases.
- **Measure:** per-issue acceptance tests (#2–#4).
- **Source:** `hakurei-core/tests/` (issues #2–#4).

## 3. AP/MP correctness

- **Definition:** a legal command reduces AP/MP exactly by its cost; overflow
  rejected.
- **Target:** 100% of turn-engine cases.
- **Measure:** unit tests on the turn engine.
- **Source:** issue #3.

## 4. Range / AoE correctness

- **Definition:** in-range AoE hits exactly the expected cells; out-of-range is
  rejected (no state change).
- **Target:** 100% of grid cases (in-range + out-of-range).
- **Measure:** grid unit tests using `characters.md` §3 spellcard catalog.
- **Source:** issue #4.

## 5. Character validity

- **Definition:** each class builds a non-empty spellcard set within its AP
  budget, and sets are distinct across classes.
- **Target:** 100% of hardcoded characters (Reimu/Marisa/Cirno).
- **Measure:** data-layer test (construct + assert).
- **Source:** issue #5.

## 6. Build / health gate

- **Definition:** `cargo test -p hakurei-core` and `nix flake check` green
  before any transport work.
- **Target:** 0 failures.
- **Measure:** CI (`.github/workflows/`).
- **Source:** `docs/agents` workflows + `docs/adr/002`.

## 7. Coverage

- **Definition:** every acceptance bullet in issues #2–#5 has ≥1 automated test.
- **Target:** 100%.
- **Measure:** test inventory vs issues, cross-checked in `qa.md`.
- **Source:** `qa.md`.

## 8. Greyboxing gate (boolean)

- **Definition:** no transport/persistence merged before the sim seam is proven.
- **Target:** true until Phase 4.
- **Measure:** PR review against the ADR-002 invariant.
- **Source:** `docs/agents/domain.md`.

## 9. Scale KPIs (defined, not yet measured — Phase 5)

| KPI                          | Definition                                     | Target | Measure                  |
| ---------------------------- | ---------------------------------------------- | ------ | ------------------------ |
| p99 command latency          | time from `Apply` to `Event` delta             | TBD    | server telemetry         |
| Concurrent players / `World` | load on single `World` actor (ADR-001 ceiling) | TBD    | load test                |
| Persistence durability       | command log survives restart                   | 100%   | Postgres checkpoint test |

Marked clearly as post-greybox; do not block Phases 1–4 on them.
