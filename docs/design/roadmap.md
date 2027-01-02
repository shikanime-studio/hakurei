# Roadmap & Milestones

> **Note:** This is the plan of the first version, from issues #1 to #5. It is kept
> as it was, and parts of it are no longer so: the game is not made with Bevy any
> more, for example. What comes next is in
> [Order of work](gdd.md#order-of-work).
>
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

## Phase 4 — Wire (DONE)

- Kameo `World` actor (ADR-003), Tonic transport over real `World`/`Event`
  (ADR-005), `WorldService` re-pointed at the combat `World`.
- Persistence (Postgres/sqlx, ADR-004): `PgCheckpoint` saves after every
  `Apply`; server loads the last checkpoint on boot when `DATABASE_URL` is set.
- **KPI:** `WorldService` emits real `World`/`Event` deltas; `keepalive`/`watch`
  green against the combat actor; `nix flake check` clean (`kpi.md` 6).

## Phase 4.5 — Playable skirmish (DONE)

- Server seeds a 2v2 skirmish (Reimu + Marisa vs two Cirnos); a background
  driver plays AI factions through the same `Apply` seam.
- Client control: mouse targeting (hover highlights, click-to-move via BFS,
  click-to-cast), spellcard selection (`1/2/3`), move/spell range highlights,
  turn banner, HP bars + damage popups, frozen tint, death handling, winner
  banner.
- **Gate:** a human can complete a battle against the AI in the Bevy client;
  `Event::Died`/`BattleEnded` reach the projection.
- **KPI:** AI determinism 100% (`ai::decide` is a pure function over `World`);
  occupancy/death/frozen expiry covered by `hakurei-core/tests/battle.rs`.

## Phase 4.6 — Tactical camera + RPG interface (DONE)

- Camera: iso projection moved to world origin; a `GameCamera` resource (pan
  target + zoom + follow) drives the `Camera2d` transform. WASD/arrows pan,
  wheel zooms toward the cursor, `F` toggles follow of the active unit.
- Interface: screen-space Bevy UI — turn banner + turn-order strip, right-side
  unit panel (HP/AP/MP bars + budgets), spellbook bar (cards with AP cost, click
  to select, affordability shading), End Turn button, contextual hint line,
  winner overlay. Active-unit reticle, iso draw-order sorting (z by gx+gy), KO
  popup on death.
- **Gate:** a human can complete a battle using only mouse + spellbook buttons;
  UI clicks never fall through to the board (`RelativeCursorPosition` gate).
- **KPI:** iso roundtrip test (`iso_transform_roundtrips_every_cell`) green;
  client runs without Bevy query-conflict panics.

## Phase 4.7 — PvM scenarios (DONE)

- `hakurei-core/src/world/scenario.rs`: named `Scenario` definitions (map size
  - spawns + optional boss HP overrides) with a registry and seed validation
    (bounds, duplicate cells/ids, >= 2 factions). Three scenarios ship:
    `skirmish` (the historical 2v2, parity-tested), `misty_lake` (3-mob PvM
    intro, 12x10), `scarlet_devil_mansion` (single 300-HP Remilia boss with a
    lifesteal kit — the first realized lore.md future-class candidate, 10x12),
    10x12). Server selects via `HAKUREI_SCENARIO` env;
    `Reset` re-seeds the same scenario (issue #35).
- **Gate:** every registered scenario seed-valid by unit test; skirmish
  byte-for-byte parity with the historical hardcoded seed; unknown env name
  falls back to skirmish.
- **KPI:** scenario seed validity 100% (`scenario.rs` unit tests).

## Phase 5 — Scale / launch (future, not yet measured)

- Concurrency, persistence durability, client prediction.
- **KPI (defined, unmeasured):** p99 command latency, concurrent players on a
  single `World` actor (ADR-001 ceiling), persistence durability (`kpi.md` 9).

## Greyboxing gates

- No transport/persistence merged before the sim seam (#2) is proven
  (ADR-002 invariant).
- `cargo test -p hakurei-core` + coverage gate green before Phase 4 (`kpi.md`
  7).

## Open-human decisions (issue #1)

- Networking model — **decided**: authoritative server + thin client (ADR-005,
  implemented).
- Persistence backend — **decided**: Postgres/sqlx, deferred to Phase 5
  hardening (ADR-004; in-memory default is the dev path).
- Art/asset pipeline — **decided**: greybox primitives with optional
  `sprites/*.png` drop-in (see `asset-sources.md`).
