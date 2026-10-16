## Problem

Turn order is a fixed `turn_order` array seeded by scenario spawn order. Dofus
uses contested initiative, which creates the pre-turn mind-game and rewards
initiative stats. hakurei's deterministic-but-static order removes a whole
tactical dimension.

## Acceptance

- [ ] Battle start derives `turn_order` from a contested initiative value (stat-
      or seed-based), not fixed spawn order.
- [ ] Inititive uses a deterministic seed (replay-safe).
- [ ] In-process test: order varies by initiative; same seed reproduces order.
- [ ] `cargo test -p hakurei-core` green.

## References

- Gap analysis: initiative system is an A-layer gap.
- `hakurei-core/src/world/types.rs` `turn_order`.
