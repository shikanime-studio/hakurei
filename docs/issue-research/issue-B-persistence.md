## Goal

Validate the deferred persistence seam end-to-end in CI, unblocking character
progression design (North-Star user story 8).

## Why now

- ADR-004 (Postgres/sqlx) seam exists: `PgCheckpoint` saves after every `Apply`
  and the server loads the last checkpoint on boot when `DATABASE_URL` is set
  (`docs/design/roadmap.md` Phase 4). It is **untested in CI** and storage is
  deferred.
- The "gain progression → persist" half of the core loop (`docs/design/gdd.md`
  §2) is absent; without a proven checkpoint layer, progression work has nowhere
  to land.

## Proposed approach

1. Add a Postgres service to CI (service container / test fixture).
2. Set `DATABASE_URL` for a `hakurei-server` integration test; assert `Apply` →
   checkpoint written → `Reset`/reboot loads identical state.
3. Keep `step` unchanged (ADR-004 invariant: persistence is transparent to the
   sim).
4. Document the storage contract so later progression work can build on it.

## References

- `docs/design/architecture.md` §2 (persistence.rs = sqlx/Postgres, deferred)
- `docs/design/roadmap.md` Phase 4 (PgCheckpoint seam), Phase 5 (durability KPI)
- `docs/design/gdd.md` §8 (progression deferred to ADR-004)
- ADR-004 (Postgres via sqlx)

## Acceptance

A CI integration test proves checkpoint save/load round-trips against real
Postgres. `step` determinism unaffected. No in-memory default regression.
