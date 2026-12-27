# Data Model

> As-built types at commit `4be2a5b`. The source is
> `hakurei-core/src/world/types.rs` and `character.rs` for the simulation,
> `hakurei-server/proto/world/world.proto` for the wire, and
> `hakurei-server/migrations/` for storage.

## 1. Four shapes of the same battle

A battle exists in four forms, and each one holds less than the one before it.

```mermaid
flowchart LR
    W["World<br/>complete state"] --> S["WorldSnapshot<br/>actor reply"]
    S --> P["proto World<br/>on the wire"]
    S --> J["world_checkpoint<br/>JSON row"]
    P --> C["ProjectionWorld<br/>client view"]
```

| Field                             | `World` | Snapshot and checkpoint         | Wire          |
| --------------------------------- | ------- | ------------------------------- | ------------- |
| Position, HP, AP, MP, alive       | yes     | yes                             | yes           |
| Statuses                          | yes     | yes                             | `frozen` only |
| Spellcards                        | full    | cost, range, effect, power, AoE | same          |
| Spellcard names                   | yes     | no                              | no            |
| Winner                            | yes     | yes                             | yes           |
| Turn order                        | yes     | no                              | no            |
| Per-entity AP/MP refill budget    | yes     | no                              | no            |
| Boss phases, cast streaks, glyphs | yes     | no                              | no            |
| Escalation counter, draw flag     | yes     | no                              | no            |

A `World` rebuilt from a snapshot uses the default kit and budget of each class
and has no boss phases. The AI driver and checkpoint loading both work this way.

## 2. Simulation types

```rust
struct World {
    tick: u64,                    // +1 for every accepted command
    entities: BTreeMap<EntityId, Entity>,
    turn_order: Vec<EntityId>,    // spawn order
    active_entity: EntityId,
    width: i32,
    height: i32,
    winner: Option<FactionId>,
    glyphs: Vec<Glyph>,           // damaging zones, with turns left
    escalation: u32,              // turns since the last damage
    boss_phases: BTreeMap<EntityId, BossPhases>,
    cast_streaks: BTreeMap<EntityId, (Coord, u32)>,
    mutual_elimination: bool,     // the battle ended in a draw
}

enum Command {
    ApplySpellcard { caster: EntityId, card_index: u32, target: Coord },
    Move { actor: EntityId, path: Vec<Coord> },   // 1 MP per cell
    EndTurn,
}

fn step(world: World, command: Command) -> (World, Vec<Event>);
```

`Entity` holds identity (`id`, `class`, `faction`), position, HP, the current AP
and MP, its refill `budget`, statuses, its spellcards and the post-battle
counters.

`Event` values are internal to the server: `Stepped`, `Rejected`, `Damage`,
`Healed`, `Moved`, `SpellCast`, `StatusApplied`, `StatusEnded`, `Died`,
`TurnEnded`, `TurnStarted`, `BattleEnded`, `Draw`, `Escalation` and
`PhaseChanged`.

## 3. Spellcards and factions

```rust
struct Spellcard {
    name: &'static str,
    ap_cost: u32,
    range: u32,          // Chebyshev distance
    aoe: AoeShape,       // Single, Cross, Radius(n)
    effect: SpellEffect, // Damage, Freeze, Drain, Push, Pull, Glyph
}
```

| Id  | Class   | AP / MP | Cards |
| --- | ------- | ------- | ----- |
| 0   | Reimu   | 7 / 5   | 4     |
| 1   | Marisa  | 8 / 4   | 3     |
| 2   | Cirno   | 7 / 6   | 3     |
| 3   | Remilia | 8 / 4   | 4     |

These are class values. The default spawn uses kit tier 3, which keeps the first
three cards and adds 1 AP.

| Id  | Faction               | Side in the shipped scenarios              |
| --- | --------------------- | ------------------------------------------ |
| 0   | Hakurei               | Player                                     |
| 1   | Forest of Magic       | Player, allied with Hakurei                |
| 2   | Youkai Mountain       | AI                                         |
| 3   | Scarlet Devil Mansion | Enemy, in `hakurei-content` scenarios only |

Only faction 2 is given to the AI when a battle starts. Every other faction,
including 3, is bound to the `dev` subject.

Range and movement use Chebyshev distance on an integer grid. The isometric view
is a client concern (see [isometric-view.md](isometric-view.md)).

## 4. Progression

Progression is account state, not battle state. It decides what a player spawns
with.

| Rule                | Value                                                    |
| ------------------- | -------------------------------------------------------- |
| XP to reach level n | `100 * (n - 1) * n / 2`, so 100, 300, 600 for L2, L3, L4 |
| Win / loss / draw   | 100 / 60 / 30 on the first play; repeats pay less        |
| Cards by level      | L1-2: one; L3-4: two; L5 and up: three                   |
| Milestones          | L7: +1 AP; L9: +2 AP and +1 MP                           |
| Enemy tier          | L1-2: tier 1; L3-6: tier 3; L7 and up: tier 7            |

The grants above come from `hakurei_core::progression`, which the server uses.
`hakurei_content::xp` holds a second table with different values. Only
`sheet::CharacterSheet::record_battle` calls it, and only tests call that.

## 5. Tables

```mermaid
erDiagram
    account ||--o| character_sheet : "subject"
    account ||--o{ inventory : "subject"
    account ||--o{ market_order : "subject"
    account {
        text subject PK
        text display_name
        timestamptz created
    }
    character_sheet {
        text subject PK
        bigint level
        bigint xp
        jsonb unlocks
        jsonb plays
        jsonb spell_points
        timestamptz updated
    }
    world_checkpoint {
        smallint id PK
        jsonb snapshot
        bigint tick
        timestamptz updated
    }
    inventory {
        text subject PK
        text item_id PK
        bigint qty
    }
    recipe {
        text output_item PK
        jsonb inputs
        text profession
        bigint skill_req
    }
    market_order {
        bigserial order_id PK
        text subject FK
        text item_id
        text side
        bigint price
        bigint qty
        timestamptz created
    }
```

- `world_checkpoint` only ever has the row `id = 0`.
- A `character_sheet` row needs its `account` row first. Saving a sheet without
  one fails, and the server ignores that failure.
- No RPC reads or writes `inventory`, `recipe` or `market_order`.
