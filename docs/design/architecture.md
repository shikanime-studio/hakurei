# Technical Architecture

> As-built description of the code at commit `4be2a5b` (2026-12-17), written
> from the source rather than from the plan. Where the code and an ADR differ,
> section 10 says so. Known gaps are in section 11, so the rest of this
> document can be read as "what runs today".

## 1. Overview

Hakurei is a turn-based tactical game with an authoritative server. One pure
function, `step(world, command) -> (world, events)`, holds all combat rules. A
Kameo actor owns the live `World` and calls `step`. A Tonic server exposes that
actor over gRPC. Clients send commands and render full snapshots; they never
compute game state.

One server process hosts **one shared battle**. Every client joins the same
`WorldActor`. The code for one actor per battle exists and is tested, but the
server does not attach it yet (section 11, gap 1).

## 2. Crates

Seven workspace members. Arrows point from a crate to what it depends on.

```mermaid
flowchart BT
    CORE["hakurei-core<br/>rules, AI policy, actor, progression"]
    CONTENT["hakurei-content<br/>scenarios, zones, campaign, tier scaling"]
    SERVER["hakurei-server<br/>gRPC, auth, AI driver, persistence"]
    CLIENT["hakurei-client<br/>generated gRPC client, no UI"]
    APP["hakurei-app<br/>gpui desktop client"]
    AGENT["hakurei-agent<br/>autonomous player, JSON gateway"]
    PLAY["hakurei-playtest<br/>match runner and critique"]

    CONTENT --> CORE
    SERVER --> CORE
    SERVER --> CONTENT
    APP --> CORE
    APP --> CONTENT
    APP --> CLIENT
    AGENT --> CLIENT
    PLAY --> AGENT
```

| Crate              | Kind      | Depends on (runtime)  | Owns                                            |
| ------------------ | --------- | --------------------- | ----------------------------------------------- |
| `hakurei-core`     | library   | none in the workspace | `step`, `ai::decide`, `WorldActor`, XP rules    |
| `hakurei-content`  | library   | core                  | Scenarios, zones, story text, boss phases       |
| `hakurei-server`   | lib + bin | core, content         | gRPC services, OIDC, AI driver, Postgres        |
| `hakurei-client`   | library   | none in the workspace | Generated client stubs, `WorldProjection`       |
| `hakurei-app`      | binary    | core, content, client | Screens, sign-in, keyring session, net thread   |
| `hakurei-agent`    | lib + bin | client                | Policies (scripted, random, LLM), stdio gateway |
| `hakurei-playtest` | lib + bin | agent                 | Campaign runs against spawned servers           |

Three rules hold in the manifests today (ADR-0009):

- `hakurei-core` depends on no other workspace crate at run time. It uses
  `hakurei-content` as a dev-dependency only.
- `hakurei-agent` never links the server or the core at run time, so it sees
  only what a player sees.
- The app uses `hakurei-core` for geometry and card data, not for simulation.

## 3. Simulation core

`hakurei-core/src/world/` holds the domain. `step` is the only function that
changes a `World`.

| Module         | Responsibility                                                     |
| -------------- | ------------------------------------------------------------------ |
| `types.rs`     | `World`, `Entity`, `Command`, `Event`, `BossPhases`, `Glyph`       |
| `sim.rs`       | `step`: turns, movement, spellcards, escalation, boss phases       |
| `grid.rs`      | Coordinates, Chebyshev range, AoE shapes, pathfinding              |
| `character.rs` | Classes, spellcards, AP/MP budgets, factions                       |
| `ai.rs`        | `decide(world, actor) -> Command`, a pure policy                   |
| `actor.rs`     | `WorldActor`: messages, event broadcast, checkpoint hook, rollback |
| `ownership.rs` | Which subject, or the AI, controls each entity                     |
| `scenario.rs`  | Three built-in encounters used at boot                             |
| `claims.rs`    | Claim ledger; nothing uses it outside its own tests                |

### Commands and events

There are three commands: `Move`, `ApplySpellcard` and `EndTurn`. An illegal
command returns `[Event::Rejected]`. `tick` advances on every accepted command.

### Rules that shape the design

- **Turn order** is spawn order. Dead entities are skipped.
- **Budgets** refill at turn start from the entity's own `budget`. A boss that
  casts three times from the same cell gets no AP on its next turn.
- **Freeze** costs one turn and then gives one turn of immunity, so an entity
  cannot be locked forever.
- **Escalation** ends stalemates. After 12 turns without damage, every living
  entity loses 5 HP each turn.
- **Victory** goes to the last side standing. Hakurei and Forest of Magic count
  as one side. If escalation kills everyone at once the battle is a draw, with
  `winner` unset.
- **Boss phases** swap a boss's spellcards when its HP crosses a threshold. At
  most one phase fires per HP change.

### Actor messages

| Message                 | Effect                                             | Used by          |
| ----------------------- | -------------------------------------------------- | ---------------- |
| `Apply`                 | Runs `step`, broadcasts events, saves a checkpoint | RPCs, AI driver  |
| `Snapshot`              | Returns a `WorldSnapshot`                          | RPCs, AI driver  |
| `Subscribe`             | Returns a broadcast receiver of `(tick, Event)`    | Streams, drivers |
| `OwnerOf`, `SetOwner`   | Read and change entity ownership                   | Services, lobby  |
| `Reset`                 | Replaces the world, reseeds ownership              | `Reset` RPC      |
| `Rollback`, `Reconcile` | Rewind or replay within the last 64 transitions    | Tests only       |

The broadcast channel holds 256 events.

## 4. Server

```mermaid
flowchart LR
    CL["clients"] -->|gRPC| INT["interceptor<br/>rate limit + OIDC"]
    subgraph P["hakurei-server process"]
        INT --> BS["BattleService<br/>world_impl.rs"]
        INT --> LS["LobbyService<br/>lobby.rs"]
        INT --> OS["OverworldService<br/>overworld.rs"]
        BS -->|ask| ACT["WorldActor<br/>one per process"]
        LS -->|ask| ACT
        ACT -->|events| AI["AI driver task<br/>ai.rs"]
        AI -->|Apply| ACT
        ACT -->|events| PW["progression watcher"]
        LS -.->|shared map| POS["zone positions<br/>in memory"]
        OS --> POS
    end
    ACT -->|checkpoint| PG[("Postgres<br/>optional")]
    PW -->|character sheets| PG
```

`bootstrap.rs` builds the three services, wraps each one in the same
interceptor, and starts two background tasks:

- **AI driver** (`ai.rs`). It listens for `TurnStarted`. If the AI owns that
  entity it waits `HAKUREI_AI_PACE_MS` (default 600), calls `ai::decide`,
  applies the result, then ends the turn. The driver acts on a world rebuilt
  from a snapshot. It stops when the battle ends or when `Reset` starts a newer
  driver.
- **Progression watcher** (`world_impl.rs`). It listens for `BattleEnded` or
  `Draw`, grants XP to each subject that owns an entity, and saves the sheet.

The wire contract is in [netcode.md](../agents/netcode.md).

### Subscriptions

A `Subscribe` stream sends the current snapshot, then a new full snapshot each
time the actor broadcasts an event. Events within 16 ms collapse into one
snapshot. Events themselves never cross the wire (ADR-0007).

## 5. Desktop client

`hakurei-app` is a gpui application (ADR-0008). `main.rs` creates the channels
and views; `shell.rs` holds the current screen.

```mermaid
stateDiagram-v2
    [*] --> Login: SSO configured
    [*] --> Prelude: dev mode
    Login --> Prelude: signed in or session restored
    Prelude --> CharacterSelect
    CharacterSelect --> World: pick Reimu or Marisa
    World --> Battle: confirm deck
    Battle --> Battle: play again
```

The UI thread does no networking. Two OS threads each run their own Tokio
runtime and talk to the UI through unbounded channels:

- `spawn_net_task` starts on the first battle. It calls `SelectCharacter`, opens
  `Subscribe`, and forwards commands. It also calls `GetState` every 20 seconds
  to detect a dead connection.
- `spawn_overworld_task` starts once a session exists. It reads the current zone
  and sends `Travel` requests.

The board is drawn with gpui's own 2D elements in a 2:1 isometric projection.
The refresh token is stored in the OS keyring, and the server address in
`<config dir>/hakurei/config.json`.

## 6. Agent and playtest

`hakurei-agent run` connects like any player and drives the entities it is given
through a `DecidePolicy`: `scripted`, `random` or `llm`. `hakurei-agent gateway`
exposes the same client as line-delimited JSON on stdin and stdout, so another
process can play.

`hakurei-playtest` starts one server per scenario, runs agents against it, and
writes a report. Balance itself is checked in process by
`hakurei-core/tests/leveled_balance.rs`, without a server.

## 7. Main flows

### A command

```mermaid
sequenceDiagram
    participant UI as gpui view
    participant N as net thread
    participant S as BattleService
    participant A as WorldActor
    participant B as Subscribe bridge

    UI->>N: Command::Cast
    N->>S: CastSpellcard
    S->>A: OwnerOf(caster)
    A-->>S: Subject
    S->>A: Apply(command)
    A->>A: step(world, command)
    A-->>B: broadcast (tick, event)
    A-->>S: events
    S-->>N: accepted
    B->>A: Snapshot
    A-->>B: WorldSnapshot
    B-->>N: World
    N-->>UI: ProjectionUpdate::Snapshot
```

### Joining a battle

```mermaid
sequenceDiagram
    participant C as Client
    participant L as LobbyService
    participant A as WorldActor

    C->>L: SelectCharacter(class, deck, spell points)
    L->>A: Snapshot, OwnerOf(entity)
    alt another subject owns the entity
        L-->>C: ALREADY_EXISTS
    else
        L->>A: SetOwner(entity, subject)
        L-->>C: entity, no battle_id
    end
```

The deck, spell points, level scaling and zone encounter all apply only when a
battle registry is attached. Without one, the request binds ownership and
ignores them.

### Sign-in

The client runs the OIDC authorization-code flow with PKCE in the system
browser and listens on `127.0.0.1` for the redirect. It checks `state` and
`nonce`, then sends the ID token as a bearer token on every RPC. The server
verifies the token against the issuer's JWKS, fetched once at start-up, and uses
the `sub` claim as the subject.

## 8. State and persistence

`DATABASE_URL` turns Postgres on. Without it, everything is in memory.

| State              | Lives in           | Survives restart | Table                  |
| ------------------ | ------------------ | ---------------- | ---------------------- |
| Battle world       | `WorldActor`       | Partly           | `world_checkpoint`     |
| Entity ownership   | `WorldActor`       | No               | none                   |
| Rollback history   | `WorldActor`       | No               | none                   |
| Zone positions     | shared map         | No               | none                   |
| XP, level, plays   | `ProgressionStore` | Yes              | `character_sheet`      |
| Spell-point build  | `SheetStore`       | Yes              | `character_sheet`      |
| Accounts           | `AccountStore`     | Yes              | `account`              |
| Inventory, recipes | `InventoryStore`   | Not wired        | `inventory`, `recipe`  |
| Market orders      | `MarketStore`      | No               | `market_order`, unused |

The checkpoint is one JSON row, replaced after each accepted command. It keeps
position, HP, AP, MP and statuses. It does not keep turn order, custom kits and
budgets, boss phases, glyphs or the escalation counter. A corrupt checkpoint
stops the server at start-up on purpose.

## 9. Configuration, build and deployment

### Server

| Variable or flag              | Default         | Effect                                        |
| ----------------------------- | --------------- | --------------------------------------------- |
| `--addr`                      | `0.0.0.0:50051` | Bind address                                  |
| `--tls-cert`, `--tls-key`     | unset           | Serve TLS; both are required together         |
| `--allow-insecure`            | off             | Allow a public bind in dev mode               |
| `HAKUREI_SCENARIO`            | `skirmish`      | Boot encounter; unknown names use the default |
| `HAKUREI_AI_PACE_MS`          | `600`           | Pause before each AI turn                     |
| `HAKUREI_MAX_CONCURRENT`      | `1024`          | See [transport-tls.md](../transport-tls.md)   |
| `HAKUREI_RATE_PER_SEC`        | `100000`        | Request rate limit for the whole process      |
| `DATABASE_URL`                | unset           | Postgres; unset means in memory               |
| `SSO_ISSUER_URL`              | unset           | OIDC issuer                                   |
| `SSO_CLIENT_ID`               | unset           | Expected token audience                       |
| `SSO_FAIL_CLOSED`             | unset           | `1` refuses to start if the JWKS cannot load  |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | unset           | Export traces and metrics                     |

For any server that others can reach, set `SSO_ISSUER_URL`, `SSO_CLIENT_ID` and
`SSO_FAIL_CLOSED=1` together.

### Client and agent

| Variable                                        | Used by | Default                                      |
| ----------------------------------------------- | ------- | -------------------------------------------- |
| `HAKUREI_SERVER`                                | app     | saved address, then `http://127.0.0.1:50051` |
| `SSO_REDIRECT_PORT`                             | app     | `48211`                                      |
| `SSO_SCOPES`                                    | app     | `openid profile email`                       |
| `HAKUREI_AGENT_API_KEY`                         | agent   | unset; required by the `llm` policy          |
| `HAKUREI_AGENT_BASE_URL`, `HAKUREI_AGENT_MODEL` | agent   | see `brain.rs`                               |

### Build and deploy

The Nix flake packages the server, agent and app, plus an OCI image of the
server. `skaffold.yaml` builds that image and renders the Kustomize overlays in
`manifests/overlays/` (`local` and `nishir`). Each overlay runs one replica with
TCP probes.

CI runs `nix flake check` (pre-commit hooks and formatting), builds the Nix
packages, and runs `cargo check` on the app for Windows. No automatic job runs
`cargo test`; run the suites locally (see
[getting-started.md](../getting-started.md)).

## 10. ADRs compared with the code

| ADR                                                    | State today                                                                           |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| [001](../adr/001-single-universe.md) single universe   | Holds: one world per process. ADR-0010 moves battles out of it.                       |
| [002](../adr/002-dofus-baseline.md) Dofus baseline     | Holds. One rejected `Move` path breaks "state unchanged" (gap 9).                     |
| [003](../adr/003-kameo-actors.md) Kameo cluster        | Partly. One local actor; no cluster, no remote actors.                                |
| [004](../adr/004-postgres-sqlx.md) Postgres            | Implemented, although the ADR text still says deferred. Saved after each command.     |
| [005](../adr/005-transport-crates.md) transport        | Tonic holds. The Bevy half is superseded by 0008.                                     |
| [0006](../adr/0006-auth-interceptor.md) interceptor    | Holds. The service it calls `WorldService` is now `BattleService`.                    |
| [0007](../adr/0007-battle-service-rpcs.md) state RPCs  | Holds.                                                                                |
| [0008](../adr/0008-gpui-client.md) gpui                | Holds, except that the board uses gpui 2D elements instead of a custom wgpu renderer. |
| [0009](../adr/0009-workspace-layering.md) layering     | Mostly holds. Scenarios still exist in both core and content (gap 4).                 |
| [0010](../adr/0010-per-battle-actors.md) battle actors | Partly. The registry is built but not attached (gap 1).                               |

## 11. Known gaps

These are places where the code does not yet do what its design intends. They
are listed so nobody mistakes them for features.

1. **Private battles are not switched on.** `bootstrap.rs` never sets
   `registry`, so `SelectCharacter` returns no `battle_id`, and zone encounters,
   decks, spell points and level scaling have no effect. Attaching the registry
   alone is not enough. A private battle has no AI driver or XP watcher, its
   player entity still belongs to `dev`, its first id is 0 (which means "shared
   battle"), its `Subscribe` stream switches to the shared battle after the
   first frame, and choosing Marisa removes Reimu from the turn order.
2. **Signed-in players cannot claim a character.** Player entities start out
   owned by the `dev` subject, and `SelectCharacter` refuses an entity that
   another subject owns.
3. **The desktop client stops at the prelude.** `shell.rs` has no case that
   draws the prelude view, and it hides the "Continue" button on that screen.
4. **Scenarios are defined twice.** The server uses the copies in
   `hakurei-core`; the balance gate uses those in `hakurei-content`. The Scarlet
   Devil Mansion differs (one enemy against two), and `bamboo_forest` exists only
   in content.
5. **The AI driver sees an incomplete world.** It rebuilds the world from a
   snapshot, which drops boss phases, cast streaks, custom kits and budgets. Live
   bosses therefore skip their movement rules and can choose cards from the wrong
   kit.
6. **XP is granted once per server start.** `awarded_winner` is never cleared on
   `Reset`.
7. **A battle restored on an AI turn does not continue.** The driver reacts only
   to `TurnStarted`, which was sent before the restart.
8. **Longer moves are rejected.** The client highlights every cell within MP
   range, but sends the clicked cell as a one-step path.
9. **A rejected `Move` can change state.** `step_move` clears the cast streak
   before it validates the command.
10. **The Kubernetes overlays do not start.** The image binds a public address
    and the overlays set neither SSO nor `--allow-insecure`, so the server exits.
    The deployment also names a different image from the one Skaffold builds.
11. **Some modules have no caller outside tests.** These are the economy stores,
    campaign progress, encounter templates, Meiling, claims, rollback and
    reconcile, and the vision policy.
