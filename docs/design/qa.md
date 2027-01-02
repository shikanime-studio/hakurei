# QA & Test Plan

> **Note:** This is the plan of the first version, from issues #1 to #5. It is kept
> as it was, and parts of it are no longer so: the game is not made with Bevy any
> more, for example. What comes next is in
> [Order of work](gdd.md#order-of-work).
>
> Test strategy that proves the spec's invariant (ADR-002 / issue #1) and every
> per-issue acceptance. In-process only — no server needed (`docs/api.md`: the
> command seam is testable without the server). Tests live in
> `hakurei-core/tests/`, mirroring the existing `actor_seam.rs` style.

## Primary invariant (ADR-002 / issue #1)

- `step(seed, command)` is deterministic and identical across runs.
- An illegal command → `Event::Rejected` and leaves state unchanged.

## Per-issue acceptance tests

### Issue #2 — World-sim seam

- Types compile.
- `step` deterministic: `step(seed, cmd) == step(seed, cmd)`.
- Illegal command → `(state, [Event::Rejected])`, state unchanged.

### Issue #3 — Turn engine

- Legal command reduces AP/MP and mutates state deterministically.
- Illegal command → `Event::Rejected`, state unchanged.
- Property: same seed + legal command → identical resulting state across runs.

### Issue #4 — Tactical grid + spellcards

- Grid coords + Chebyshev/Manhattan range compute correctly.
- In-range AoE hits expected cells (use `characters.md` §3 catalog).
- Out-of-range spellcard → rejected, no state change.

### Issue #5 — Characters & factions

- Reimu/Marisa/Cirno build with distinct spellcard sets.
- Each set non-empty and within its AP budget.

## Test approach

- **Property-based:** same seed → same state (determinism, #2/#3).
- **Unit:** range math, AoE cell enumeration, rejection paths (#4).
- **Data-layer:** construct characters, assert validity (#5).
- All in-process; the `step` function is pure and actor-independent.

## Where tests live

- `hakurei-core/tests/sim_seam.rs` (issue #2, #3).
- `hakurei-core/tests/grid_spellcard.rs` (issue #4).
- `hakurei-core/tests/characters.rs` (issue #5).

## Coverage gates

- Each issue acceptance bullet has ≥1 test (see `kpi.md` 7).
- `cargo test -p hakurei-core` green before any transport work (`kpi.md` 6).
- `nix flake check` clean before merge (`kpi.md` 6).
