# Data Model & Type Spec

> Pseudo-Rust shapes the implementer will encode for issues #2–#5. No
> implementation. Mirrors future types in `hakurei-core/src/world/`. Fields are
> limited to what the issues name (YAGNI).

## 1. `World` (Gensokyo state) — #2

```rust
struct World {
    tick: u64,                 // monotonic revision
    entities: Vec<Entity>,     // combatants + props (placeholder for #2)
}
// NOTE: current proto `World { tick }` is a strict subset; grows per §9.
```

## 2. `Command` enum — #3, #4

```rust
enum Command {
    ApplySpellcard { caster: EntityId, card: SpellcardId, target: Coord },
    Move { actor: EntityId, path: Vec<Coord> }, // MP cost = path len
    EndTurn,
}
// Illegal command (overflow / out of range / wrong turn) -> Event::Rejected.
```

## 3. `Event` enum — #2, mirrors proto

```rust
enum Event {
    Stepped,            // a legal command applied (proto already has Stepped {})
    Rejected,           // illegal command; state unchanged
    // future deltas: Damage, Move, StatusApplied, ...
}
```

## 4. `step` contract — #2 (verbatim)

```rust
fn step(state: World, command: Command) -> (World, Vec<Event>);
// Deterministic: step(seed, cmd) == step(seed, cmd).
// Illegal command: (state, vec![Event::Rejected]).
```

## 5. `Character` — #5

```rust
struct Character {
    id: EntityId,
    class: ClassId,        // Reimu / Marisa / Cirno
    faction: FactionId,
    spellcard_set: Vec<Spellcard>, // non-empty, within AP budget
    ap_budget: u32,
    mp_budget: u32,
}
```

## 6. `Spellcard` — #4, #5

```rust
struct Spellcard {
    id: SpellcardId,
    name: String,
    ap_cost: u32,
    range: u32,            // Chebyshev/Manhattan per #4
    aoe: AoeShape,         // e.g. Single, Cross, Radius
    effect: Effect,        // minimal: damage / status
}
enum AoeShape { Single, Cross, Radius(u32) }
```

## 7. `Faction` — #5

```rust
struct Faction {
    id: FactionId,
    name: String,
    relations: Vec<(FactionId, Relation)>, // ally / rival (PvP)
}
```

## 8. Grid coords & range — #4

```rust
struct Coord { x: i32, y: i32 }
// distance: Chebyshev | Manhattan (pick one per spellcard).
fn chebyshev(a: Coord, b: Coord) -> u32 { /* max(|dx|,|dy|) */ }
fn manhattan(a: Coord, b: Coord) -> u32 { /* |dx| + |dy| */ }
```

## 9. Mapping to `world.proto`

Current proto (`hakurei-server/proto/world/world.proto`):

- `World { tick }` → add `entities` (or keep minimal until #2 lands).
- `Event { Stepped }` → add `Rejected` (+ future deltas as the sim grows).
- `Command` is **not** on the wire yet; when added (issue #2 commands), it is a
  one-line wrapper over `apply`, not a reshaped wire type (netcode.md note).

## 10. Isometric client rendering (ADR-005 client ceiling)

The server grid is an integer lattice. The Bevy client renders it with a 2:1
dimetric isometric projection (see `isometric-view.md` for the transform and
mouse→grid inverse). Range/AoE math stays Chebyshev on the logical grid; only
the visual projection is isometric.

## 11. Schema (wire + core types)

The proto messages (`hakurei-server/proto/world/world.proto`) and the core types
share one shape; the server maps between them 1:1 (`convert_event`,
`convert_command`). Relationship legend: a `WatchResponse` carries one
`Snapshot` or one `Event`; a `Command` is one of three kinds.

```mermaid
erDiagram
    World ||--o{ EntityState : "entities"
    EntityState ||--|| Coord : "pos"
    EntityState {
        uint32 id
        uint32 class
        uint32 faction
        uint32 hp
        uint32 max_hp
        uint32 ap
        uint32 mp
        bool alive
    }
    World {
        uint64 tick
        uint32 active_entity
        uint32 width
        uint32 height
        uint32 winner
    }
    Coord {
        int32 x
        int32 y
    }
    Command ||--o| ApplySpellcard : "one of"
    Command ||--o| Move : "one of"
    Command ||--o| EndTurn : "one of"
    Command {
        uint32 caster
        uint32 card_index
    }
    ApplySpellcard {
        uint32 caster
        uint32 card_index
        Coord target
    }
    Move {
        uint32 actor
        Coord path
    }
    Event ||--o| Damage : "one of"
    Event ||--o| Moved : "one of"
    Event ||--o| SpellCast : "one of"
    Event ||--o| TurnStarted : "one of"
    Event {
        uint32 target
        uint32 amount
    }
    WatchResponse ||--o| Snapshot : "first"
    WatchResponse ||--o| Event : "then live"
```

Core mirror (Rust): `world::World` ↔ `World`, `world::Command` ↔ `Command`,
`world::Event` ↔ `Event`, `world::Entity` ↔ `EntityState`. Determinism contract
(`step`) is unchanged by the wire mapping.
