## Research finding (refine)

Read-only mapping of `StatusKind` + application today, and what adding Haste /
Blind / Silence / Regen / ArmorBreak / Mark implies. Code at HEAD `f854a44`,
files `hakurei-core/src/world/{types,sim,actor,character,ai}.rs`.

### StatusKind site

- `types.rs:199` — `StatusKind` is a **unit enum** (`Frozen` only), derives
  `Debug, Clone, Copy, PartialEq, Eq, serde::{Serialize,Deserialize}`.
- It is carried only on `Entity.statuses: Vec<StatusKind>` (`types.rs:99`) and
  surfaced in `Event::StatusApplied/StatusEnded { status }` (`types.rs:169-177`)
  and `EntitySnapshot.statuses` (`actor.rs:29`).
- **Only persisted surface:** the actor checkpoints `WorldSnapshot`
  (`actor.rs:122`), which contains `EntitySnapshot.statuses`. `World`/`Entity`
  themselves do **not** derive serde — so `StatusKind` is serialized _only_ via
  the snapshot `statuses` vec, not via the live `World`.
- `EntitySnapshot` has **no version field** (`actor.rs:37-45`) — there is no
  built-in snapshot migration guard.

### How statuses are applied today

- The **only** apply path is `SpellEffect::Freeze` inside `step_spellcard`
  (`sim.rs:378-388`): pushes `Frozen`, emits `StatusApplied`, gated by
  idempotency (`!contains(Frozen)`) and `freeze_immune`.
- There is **no `Command::ApplyStatus`** — everything funnels through
  `SpellEffect` on a spellcard. So the new statuses must arrive either as new
  `SpellEffect` variants (that push the matching `StatusKind`) or via a new
  command/effect path.
- `is_frozen()` (`types.rs:119`) is a hard-coded single-variant helper; new
  statuses need a general `has_status(kind)` or per-status predicates.

### Per-status effect sites

Freeze (existing, unchanged): **turn-start** — zero AP/MP for the frozen entity,
plus the one-shot `freeze_immune` (`sim.rs:189-201`).

- **Haste** → turn-start: boost the AP/MP refresh (`sim.rs:202-213` budget
  path).
- **Regen** → turn-start or turn-end: heal HP.
- **Blind** → cast/move: shrink effective range / force miss.
- **Silence** → cast: block `Command::ApplySpellcard` for the silenced caster
  (gate beside `is_frozen()` at `sim.rs:308`).
- **ArmorBreak** → damage: amplify incoming damage in the `Damage` branch
  (`sim.rs:367-377`).
- **Mark** → damage: marker consumed on hit (or persistent damage amp) on the
  marked target.

### Decay model

- Freeze decays by **clear-at-next-turn-start** (`sim.rs:195`
  `ent.statuses.clear()` when the frozen entity's turn arrives).
- There is **no per-status duration counter**. Haste/Regen/Blind/Silence/
  ArmorBreak/Mark need a duration mechanism → change `Entity.statuses` from
  `Vec<StatusKind>` to `Vec<(StatusKind, u32)>` (status + remaining turns) or a
  `BTreeMap<StatusKind, u32>`, ticked down in `step_end_turn`.
- **Latent bug to fix while here:** `ent.statuses.clear()` at `sim.rs:195` wipes
  _all_ statuses when a frozen entity thaws. A Haste+Frozen stack would drop
  Haste. Switch to `retain(|s| *s != Frozen)` so other active statuses survive a
  freeze.

### Snapshot impact

- `StatusKind` is a serde unit enum → encoded as a string. Adding variants is
  **forward-compatible** (old snapshots with only `"Frozen"` deserialize under
  new code) but **backward-incompatible** (new snapshots with new variants fail
  under old code). No `#[serde(tag)]`, so plain.
- If durations are added (`Vec<(StatusKind,u32)>`), `EntitySnapshot.statuses`
  shape changes → **checkpoint restore/replay breaks** for existing persisted
  snapshots (no version field to branch on). Requires a snapshot version bump
  - migration, or accept a breaking change for that release.
- `SpellcardCap.effect: u32` (`actor.rs:152-156`, `0=Damage/1=Freeze/2=Drain`)
  is _in_ the persisted snapshot and is the client contract. New `SpellEffect`
  variants must extend that discriminant (→ 3..8) and `hakurei-client` must be
  updated to interpret them.
- `ai.rs:71` has an **exhaustive** `match card.effect`; adding `SpellEffect`
  variants is a compile error there until each is scored.
- Any `StatusKind` enum growth and the `statuses` vec-shape change are
  exhaustive-match-breaking across `sim.rs`, `ai.rs`, `actor.rs`,
  `character.rs`.

### Minimal viable implementation sketch

1. Add the 6 variants to `StatusKind` (types.rs:201).
2. Add matching `SpellEffect` variants (character.rs:29) OR a new apply path;
   extend `SpellcardCap.effect` discriminant + client.
3. Replace `Entity.statuses: Vec<StatusKind>` with `Vec<(StatusKind,u32)>`; tick
   durations in `step_end_turn`; fix the `clear()` → `retain` bug.
4. Wire each effect site: turn-start (Haste/Regen), cast-block (Silence),
   range/cast (Blind), damage-amp (ArmorBreak/Mark), with `Event` emissions.
5. Keep Freeze behavior bit-identical; bump snapshot version if `statuses` shape
   changes; add in-process tests (issue acceptance) and keep
   `cargo test -p hakurei-core` green.
