## Research finding (refine)

Investigated the spawn/seam overlap for #189 (sidekick/companion) against the
current `hakurei-core` code at HEAD `f854a44`.

### Summon vs sidekick distinction

- The battle `World` (`hakurei-core/src/world/types.rs:48`) is **per-battle**
  state. `World` is rebuilt from the scenario registry on every battle start
  (`scenario.rs` `find_scenario` → `Scenario.spawns`), so anything living only
  inside `World.entities`/`World.turn_order` dies at battle end.
- A **summon (#173)** is battle-scoped: materialized into `World` at cast time
  and discarded when the battle ends.
- A **sidekick (#189)** is **persistent across battles**. It therefore must NOT
  live in `World`; it must live in a layer that survives battle boundaries.

### Persistent state location (Character #178)

- The natural persistent home is the player's **`Character` model**
  (`docs/design/data-model.md` §5:
  `id, class, faction, spellcard_set, ap_budget, mp_budget`) — the same object
  that already represents a player's avatar. A sidekick is effectively a second
  `Character` bound to the player's `Owner` (`ownership.rs` `OwnershipRegistry`,
  issue #15/#20).
- Concretely: the player's persistent roster (Character + companion Character)
  should be re-seeded into each new `World` at battle init, the same way
  `Scenario.spawns` are. I.e. the sidekick is an _extra, owner-derived_ spawn
  list, not a battle command.

### Reuse of summon spawn

- Both paths ultimately call `spawn_entity` / `spawn_entity_with_kit`
  (`sim.rs:39` / `:57`) — the #88 kit-injection seam. The `Entity` produced
  (`types.rs:89`: class/faction/pos/hp/ap/mp/spellcard_set/budget) already holds
  everything a sidekick needs; no new combat struct is required.
- Difference is **only where/when the spawn is sourced**: summon = spawned
  mid-battle by a caster command; sidekick = spawned at battle **init** from the
  persistent Character, and re-spawned every battle. So the sidekick reuses the
  summon spawn logic but is seeded like a scenario `Spawn`.

### Open seam gap: "acts on owner's initiative"

- `turn_order` is a `Vec<EntityId>` advanced cyclically in `step_end_turn`
  (`sim.rs:139-158`). `spawn_entity_with_kit` currently **always `push`es to the
  end** of `turn_order` (`sim.rs:82`).
- For a sidekick to act on the owner's initiative, its entity id must be
  **inserted adjacent to (or at) the owner's slot**, not appended. This needs an
  insert-at-position spawn variant (or grouping the sidekick right after the
  owner in `turn_order`). Same gap applies to summon initiative.

### Overlap #173 / #178

- Overlaps **#173** (summons, battle-scoped): shares the `spawn_entity_with_kit`
  seam and the `turn_order` initiative concern; recommend a shared "owner →
  entity initiative binding" helper rather than two ad-hoc solutions.
- Depends on **#178** (Character model): the sidekick is a persistent Character
  in the owner's roster; #189 cannot land before the Character model carries a
  companion field / companion-roster concept.
