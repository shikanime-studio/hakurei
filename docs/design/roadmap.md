# Roadmap & Milestones

> Maps spec issues #1–#5 to phases with verification gates (greyboxing →
> shippable) and a KPI target per phase. KPI definitions live in `kpi.md`.

## Dependency chain

```text
#1 (spec)
 ├─ #2 World-sim seam (no dep)
 │   └─ #3 Turn engine (blocked by #2)
 │       ├─ #4 Tactical grid + spellcards (blocked by #3)
 │       └─ #5 Characters & factions   (blocked by #3)
 └─ ADRs #001–#005 (decided)
```

## Phase 0 — Spec & ADRs (DONE)

- Issues #1, ADRs #001–#005.
- Gate: spec + decisions recorded.

## Phase 1 — Sim seam (#2)

- Deliver `step(state, command) -> (state, Vec<Event>)` + `World`/`Command`/
  `Event` types, pure & deterministic.
- **Gate:** `step` deterministic; illegal → `Event::Rejected` + unchanged state.
- **KPI:** sim determinism 100%; illegal-command rejection 100% (see `kpi.md`
  1–2).

## Phase 2 — Turn engine (#3)

- AP/MP spend per turn; reject illegal commands.
- **Gate:** legal reduces AP/MP deterministically; illegal → `Rejected`,
  unchanged.
- **KPI:** AP/MP correctness 100%; same-seed replay identical (`kpi.md` 3).

## Phase 3 — Grid+spellcards (#4) & Characters (#5) — parallel after #3

- #4: isometric grid coords + Chebyshev/Manhattan range; spellcard AoE.
- #5: Reimu/Marisa/Cirno with distinct spellcard sets within AP budget.
- **Gate:** in-range AoE hits expected cells; out-of-range rejected; characters
  valid.
- **KPI:** range/AoE correctness 100%; character validity 100% (`kpi.md` 4–5).

## Phase 4 — Wire (post-greybox)

- Kameo `World` actor (ADR-003), Tonic transport over real `World`/`Event`
  (ADR-005), re-point `WorldService` from presence to combat `World`.
- Persistence (Postgres/sqlx, ADR-004) lands here or later.
- **KPI:** `WorldService` emits real `World`/`Event` deltas; `keepalive`/`watch`
  green against the combat actor; `nix flake check` clean (`kpi.md` 6).

## Phase 5 — Scale / launch (future, not yet measured)

- Concurrency, persistence durability, client prediction.
- **KPI (defined, unmeasured):** p99 command latency, concurrent players on a
  single `World` actor (ADR-001 ceiling), persistence durability (`kpi.md` 9).

## Greyboxing gates

- No transport/persistence merged before the sim seam (#2) is proven
  (`docs/agents/domain.md` greyboxing note, ADR-002 invariant).
- `cargo test -p hakurei-core` + coverage gate green before Phase 4 (`kpi.md`
  7).

## Open-human decisions (issue #1)

- Networking model (authoritative + thin client assumed).
- Persistence backend (deferred, ADR-004).
- Art/asset pipeline (out of engineering scope).
