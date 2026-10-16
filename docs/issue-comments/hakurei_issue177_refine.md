## Research finding (refine)

Mapping the touchpoints for contested initiative + replay-safe seed (issue

# 177). Read-only code survey of `hakurei-core` at HEAD `f854a44`

## 1. `turn_order` build site

- `World::new` (`hakurei-core/src/world/sim.rs:20-32`) starts
  `turn_order: Vec::new()` — empty.
- `World::spawn_entity_with_kit` (`sim.rs:57-87`, append at **`sim.rs:82`**)
  does `self.turn_order.push(id)` — entities are appended **in spawn order**, no
  comparison, no initiative.
- `Scenario::build` (`hakurei-core/src/world/scenario.rs:103-140`) iterates
  `self.spawns` (`scenario.rs:107-124`) and calls `world.spawn_entity(...)` in
  that literal order. So the spawn-list order in
  `skirmish()`/`misty_lake()`/`scarlet_devil_mansion()` (`scenario.rs:35-95`) is
  the entire turn order.
- `step_end_turn` (`sim.rs:139-159`) only advances `active_entity` by finding
  its index and stepping `(idx+1) % len`, skipping dead entities. **It never
  re-derives or re-sorts `turn_order`.**

**Conclusion: `turn_order` is fixed from spawn order and never recomputed after
`build`.** Confirmed contested-initiative gap.

### 2. Initiative stat location

**None exists today.** `Entity` (`hakurei-core/src/world/types.rs:89-110`) has
no initiative field (fields: id, class, faction, pos, hp, max_hp, ap, mp, alive,
statuses, freeze_immune, spellcard_set, budget). The class table only supplies
`(ap, mp)` via `budget_for_class` + `spellcards_for_class` (`sim.rs:7`). `Spawn`
(`scenario.rs:10-31`) carries id/class/faction/pos/hp_override only. A repo-wide
search for `initiative` in `hakurei-core/src` returns **0 matches**.

**Conclusion:** contested initiative needs a new home — either a per-`Entity`
`initiative` field set at spawn, or a per-`ClassId` base initiative in the class
table (then read into `Entity` at `spawn_entity_with_kit`).

### 3. RNG / seed availability for replay

**No global seed or RNG exists in the core sim.** `step` is
`pub fn step(world: World, command: Command)` (`sim.rs:121`) — the
`step(seed, cmd)` wording at `sim.rs:119` is a **stale doc comment**, not the
real signature. No `rng`/`rand`/`StdRng`/`seed` field anywhere in
`hakurei-core/src`. The only source-level `seed` is `ownership::seed_registry`
(`actor.rs:93,206`) — "seed" = establish ownership, unrelated.

Determinism today is purely emergent: no randomness + identical command replay.
There is **no seed field to make a contested roll reproducible.**

(For completeness: tests use an isolated `seed: u32` RNG only for _AI player_
decisions — `tests/leveled_balance.rs:142`, `tests/population_playtest.rs:120`
`fast_rand` — never threaded into `step`.)

**Conclusion:** satisfying "initiative uses a deterministic seed (replay-safe)"
requires adding a seed (e.g. `World::seed: u64` plumbed through `build`/`step`,
or a `seed` arg) and a seeded RNG (`rand::SeedableRng`/`rand_chacha`) at the
initiative-roll site.

### 4. Sort site

**No sort site exists.** A search for any `sort`/`sort_by` on `turn_order` in
`hakurei-core/src` returns nothing (the only sorts are unrelated
`freed`/`roster` sorts in `claims.rs:55,83`). The natural insertion point is
right after the spawn loop in `Scenario::build` (`scenario.rs:124-129`): compute
each entity's initiative, then `world.turn_order.sort_by_key(|&id| …)` (and keep
`active_entity` as the first after sort, or `reverse()` for high-init-first).

### Candidate solution sketch (for the eventual PR, not implemented here)

1. Add `initiative` to `Entity` (or per-`ClassId` base + spawn-time copy).
2. Add `World::seed: u64`; thread it from `Scenario::build` (or a
   `World::new_with_seed`) and into `step`.
3. After the spawn loop in `Scenario::build`, roll contested initiative with a
   seeded RNG and `world.turn_order.sort_by(|a,b| init_cmp).reverse()`; set
   `active_entity = turn_order[0]`.
4. In-process test: same seed → identical order; different initiative →
   different order; `cargo test -p hakurei-core` green.

### References

- `hakurei-core/src/world/sim.rs:20-32,57-87,121,139-159`
- `hakurei-core/src/world/types.rs:51,89-110`
- `hakurei-core/src/world/scenario.rs:10-31,103-140`
- `hakurei-core/src/world/actor.rs:93,206`
