# Data model

The types of a duel, the tables, and what of it is on the wire. The source
is `hakurei-core/src/world/types.rs` and `character.rs` for the simulation,
`hakurei-proto/proto/world/world.proto` for the wire, and `hakurei-server/migrations/`
for storage.

## 1. Three shapes of the same battle

```mermaid
flowchart LR
    W["World<br/>complete state"] --> J["battle row<br/>complete state as JSON"]
    J --> W
    W --> P["proto World<br/>on the wire"]
    P --> C["ProjectionWorld<br/>client view"]
```

The row holds everything, so a loaded battle continues exactly where it stopped.
The wire holds what a client draws:

| Field                          | `World` and row | Wire          |
| ------------------------------ | --------------- | ------------- |
| Position, HP, AP, MP, alive    | yes             | yes           |
| Statuses                       | yes             | `frozen` only |
| Spellcards and their cooldowns | full            | yes           |
| Declared cards, glyphs, graze  | yes             | yes           |
| Winner                         | yes             | yes           |
| Turn order                     | yes             | no            |
| Per-entity AP/MP refill budget | yes             | no            |
| Boss phases, cast streaks      | yes             | no            |
| Escalation counter, draw flag  | yes             | no            |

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
    declared: Vec<DeclaredCard>,  // cards that go off on the caster's next turn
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
and MP, its refill `budget`, statuses, its spellcards with their `cooldowns`,
`graze`, a boss's `counter` card with the `round_damage` that sets it off, and
the post-battle counters.

`Event` values are internal to the server: `Stepped`, `Rejected`, `Damage`,
`Healed`, `Moved`, `SpellCast`, `StatusApplied`, `StatusEnded`, `Died`,
`TurnEnded`, `TurnStarted`, `BattleEnded`, `Draw`, `Escalation`, `PhaseChanged`,
`CardDeclared`, `CounterDeclared`, `CardUnleashed`, `CardBroken` and `Grazed`.

## 3. Spellcards and factions

```rust
struct Spellcard {
    name: Cow<'static, str>,
    ap_cost: u32,
    range: u32,          // Chebyshev distance
    aoe: AoeShape,       // Single, Cross, Radius(n), Beam(n)
    effect: SpellEffect, // Damage, Freeze, Drain, Push, Pull, Glyph
    cooldown: u32,       // own turns before the next cast, 0 for no limit
    declared: bool,      // goes off at the start of the caster's next turn
}
```

| Id  | Class   | AP / MP | Cards |
| --- | ------- | ------- | ----- |
| 0   | Reimu   | 7 / 5   | 4     |
| 1   | Marisa  | 8 / 4   | 4     |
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
| 4   | Unaligned             | Enemy, people on nobody's side             |

Factions 0 and 1 fight as one alliance and are the only ones players command.
The server plays every other faction.

Range and movement use Chebyshev distance on an integer grid. The isometric view
is a client concern (see [Isometric view](isometric-view.md)).

## 4. Progression

Progression is account state, not battle state. It decides what a player spawns
with.

| Rule                | Value                                                    |
| ------------------- | -------------------------------------------------------- |
| XP to reach level n | `100 * (n - 1) * n / 2`, so 100, 300, 600 for L2, L3, L4 |
| Win / loss / draw   | 100 / 60 / 30 on the first play; repeats pay less        |
| Cards by level      | L1-2: one; L3-4: two; L5 and up: three                   |
| Spell points        | One per level gained, for each character; 5 per card     |
| Party               | Every player character has the kit of the player's level |
| Milestones          | L7: +1 AP; L9: +2 AP and +1 MP                           |
| Enemy tier          | Tiers 1, 3, 5, 7 and 9, each from that level up          |
| Repeated losses     | From the 2nd: a tier down and 20% off, up to 3 times     |

The grants above come from `hakurei_core::progression`, the only XP rules.

## 5. Tables

```mermaid
erDiagram
    account ||--o| character_sheet : "subject"
    account ||--o{ inventory : "subject"
    account ||--o{ lot : "number"
    account ||--o{ donation : "number"
    account ||--o| support : "number"
    account ||--o{ faith : "number"
    account ||--o{ incident_help : "number"
    account ||--o{ errand : "number"
    account ||--o| rank : "number"
    account ||--o| ranked_wait : "number"
    account ||--o{ ranked_duel : "number, twice"
    battle ||--o| ranked_wait : "id"
    account {
        text subject PK
        bigint number UK "what others see"
        text name UK "in any case; null until chosen"
        timestamptz created
    }
    account ||--o| party_member : "number"
    account ||--o{ party_invite : "number"
    account ||--o{ friendship : "number"
    account ||--o{ block : "number"
    account ||--o{ report : "number"
    account ||--o| guild_member : "number"
    account ||--o{ guild_invite : "number"
    guild ||--|{ guild_member : "id"
    guild ||--o{ guild_invite : "id"
    account ||--o| trade_side : "number"
    account ||--o{ trade_invite : "number"
    trade ||--|{ trade_side : "id"
    party ||--|{ party_member : "id"
    party {
        bigint id PK
    }
    party_member {
        bigint player PK
        bigint party FK
        timestamptz joined
    }
    party_invite {
        bigint guest PK
        bigint host PK
        timestamptz sent
    }
    friendship {
        bigint asker PK
        bigint friend PK
        timestamptz asked
        timestamptz accepted "null until they agree"
    }
    block {
        bigint player PK
        bigint blocked PK
        timestamptz since
    }
    report {
        bigint id PK
        bigint reporter FK
        bigint reported FK
        text name "what they were called then"
        text reason
        text note
        text[] heard "as the reporter's client sent it"
        timestamptz created
        timestamptz closed "null until somebody has looked"
    }
    guild {
        bigint id PK
        text name UK "in any case"
        timestamptz founded
    }
    guild_member {
        bigint player PK
        bigint guild FK
        smallint rank "1 member, 2 officer, 3 leader"
        timestamptz joined
    }
    guild_invite {
        bigint guest PK
        bigint guild PK
        bigint host FK
        timestamptz sent
    }
    trade {
        bigint id PK
        bigint revision "counts the changes to the offers"
    }
    trade_side {
        bigint player PK
        bigint trade FK
        boolean agreed
        jsonb items
    }
    trade_invite {
        bigint guest PK
        bigint host PK
        timestamptz sent
    }
    character_sheet {
        text subject PK
        bigint level
        bigint xp
        jsonb plays
        jsonb losses
        jsonb spell_points
        timestamptz updated
    }
    battle {
        bigint id PK
        bigint revision
        bigint claim
        jsonb start
        jsonb state
        timestamptz created
        timestamptz updated
    }
    location {
        text subject PK
        text zone
        int x "cell of the land"
        int y
        bigint battle FK
        timestamptz seen
    }
    story {
        text subject PK
        text finished
        timestamptz updated
    }
    node {
        text url PK
        timestamptz expires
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
    first_win {
        text scenario PK
        bigint week
        bigint[] winners "numbers of accounts"
    }
    duel_count {
        bigint week PK
        text scenario PK
        bigint won
        bigint lost
    }
    donation {
        bigint week PK
        bigint player PK
        bigint offerings
    }
    support {
        bigint player PK
        text side "nothing after leaving one"
        bigint week "of the last choice"
    }
    errand {
        bigint day PK "since 1970-01-01, UTC"
        bigint player PK
        text errand PK
        boolean done "false while a message is carried"
    }
    rank {
        bigint player PK
        integer rating "1000 at first"
        bigint won
        bigint lost
        bigint drawn
    }
    ranked_wait {
        bigint player PK
        bigint battle FK
        timestamptz since
    }
    ranked_duel {
        bigint battle PK
        bigint one "the lower number"
        bigint other
        timestamptz ended
    }
    incident_help {
        bigint week PK
        bigint player PK
        bigint won
        boolean feasted
    }
    faith {
        bigint week PK
        text zone PK
        text side PK
        bigint player PK
        bigint earned
    }
    lot {
        bigint id PK
        bigint seller FK
        text item_id
        bigint count
        bigint price "for all of them, in offerings"
        timestamptz listed
        timestamptz sold "null until somebody buys it"
    }
```

- `battle.id` is random. `revision` counts saves and loads; a save succeeds only
  if the revision is still the one it read. `claim` is a random number that
  changes each time a server loads the battle (ADR-0011). `state` holds the
  scenario, the creator, the seats and the world, and `start` the world that
  `Reset` returns a practice battle to.
- `node` lists the live servers. `location` has no row for a player who never
  left the shrine.
- `story.finished` is the id of the last story step the player finished
  ([Story](story.md)).
- `party` is a group of players, which SQL has another use for. It has at least
  two members. A `party_invite` counts for a minute after `sent`.
- `friendship` has one row for two players, whoever asked. Turning somebody down
  deletes it.
- A `block` works one way: `player` hears nothing from `blocked`. A `report` waits
  for whoever runs the game ([Moderation](../moderation.md)).
- A `guild` has at least one member and exactly one leader. Whoever changes its
  members locks its row first.
- A `character_sheet` row needs its `account` row first. `SelectCharacter`
  creates it, and so do `LookAround` and every `SocialService` call.
- A `trade` has two sides. Whoever changes one locks the `trade` row first.
  Offered items stay in `inventory` until both agree, and the trade is deleted
  when it ends.
- `inventory` rows are changed in the order of subject and item, so that two
  transactions never wait for each other. A row can reach 0 and stays.
- The items of a `lot` are not in `inventory`. The row of a sold one stays for a
  week, so that the seller sees it. Whoever buys changes the `lot` row first and
  then the bags.
- `first_win`, `duel_count` and `donation` are what the newspaper prints. Weeks are
  counted from its first issue. A battle that ends changes `duel_count` last,
  because all battles of a kind share its row.
- `faith` has a row for each player, not one for each side, so that battles that end
  together do not wait for each other. Who leads a region is not stored: it is the
  side with the larger sum of the week before.
- Which incident a week has follows from its number, and how far everybody has come is
  the sum of `duel_count`. `incident_help` only says who won a part of these duels.
- Which errands a day has follows from its number. `errand` only says which of them a
  player has begun or done, and rows of past days are of no use.
- `ranked_wait` says who waits for a ranked duel, in which battle. Whoever begins to
  wait takes an advisory lock first, so that two who come at the same moment meet.
  `ranked_duel` counts how often the same two have played within a day.
- No RPC reads or writes `recipe`.
