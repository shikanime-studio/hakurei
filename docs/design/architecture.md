# Technical Architecture

> As-built description of the code, written from the source rather than from the
> plan. Where the code and an ADR differ, section 10 says so. Known gaps are in
> section 11, so the rest of this document can be read as "what runs today".

## 1. Overview

Hakurei is a turn-based tactical game with an authoritative server. One pure
function, `step(world, command) -> (world, events)`, holds all combat rules. A
Kameo actor owns each battle's `World` and calls `step`. A Tonic server exposes
the battles over gRPC. What is not about Hakurei, such as saving battles and
finding their server, is an SDK of its own, `hakurei-gameserver` (ADR-0015). Clients send commands and render full snapshots; they
never compute game state.

Every battle has **its own actor and its own database row** (ADR-0010). A battle
can stop after any command and continue from its row, on the same server or on
another one. Battles share nothing, so one never waits for another.

Any number of servers can run together on one database, and each battle has one
owner among them (ADR-0011). Clients connect to any server.

## 2. Crates

The workspace members, without the scripts in `pack-scripts/`. Arrows point from a
crate to what it depends on.

```mermaid
flowchart BT
    CORE["hakurei-core<br/>rules, AI policy, progression"]
    PROTO["hakurei-proto<br/>world.proto and its generated types"]
    CONTENT["hakurei-content<br/>scenarios, land, campaign, reads packs/"]
    SCRIPT["hakurei-script<br/>for authors of scripts"]
    HOST["hakurei-script-host<br/>runs the scripts of packs"]
    SDK["hakurei-gameserver<br/>rooms, ownership, events, auth"]
    SERVER["hakurei-server<br/>gRPC services, battles, what is saved"]
    CLIENT["hakurei-client<br/>gRPC client helpers, no UI"]
    APP["hakurei-app<br/>gpui desktop client"]
    LAUNCHER["hakurei-launcher<br/>installs the app"]
    DOWNLOADS["hakurei-downloads<br/>download server"]
    LOGIN["hakurei-login<br/>OIDC sign-in"]
    AGENT["hakurei-agent<br/>autonomous player, JSON gateway"]
    PLAY["hakurei-playtest<br/>match runner and critique"]

    CONTENT --> CORE
    SERVER --> CORE
    SERVER --> CONTENT
    SERVER --> HOST
    HOST --> CONTENT
    HOST --> SCRIPT
    SERVER --> PROTO
    SERVER --> SDK
    CLIENT --> PROTO
    APP --> CORE
    APP --> CONTENT
    APP --> CLIENT
    APP --> LOGIN
    LAUNCHER --> LOGIN
    DOWNLOADS --> SDK
    AGENT --> CLIENT
    PLAY --> AGENT
```

| Crate              | Kind      | Depends on (runtime)  | Owns                                            |
| ------------------ | --------- | --------------------- | ----------------------------------------------- |
| `hakurei-core`     | library   | none in the workspace | `step`, `ai::decide`, XP rules                  |
| `hakurei-content`  | library   | core                  | Scenarios, the land, story text, content packs  |
| `hakurei-script`   | library   | none in the workspace | What a script sees and answers (ADR-0020)       |
| `hakurei-script-host` | library | core, content, script | Runs WebAssembly scripts within limits        |
| `hakurei-proto`    | library   | none in the workspace | The wire schema and the types generated from it |
| `hakurei-gameserver` | library | none in the workspace | Room actors, ownership, events, OIDC, telemetry |
| `hakurei-gameserver-operator` | binary | gameserver | Kubernetes operator for clusters of SDK servers |
| `hakurei-server`   | lib + bin | core, content, script-host, proto, gameserver | gRPC services, battles, players' tables |
| `hakurei-client`   | library   | proto                 | Connection helpers, `WorldProjection`           |
| `hakurei-app`      | binary    | core, content, client, login | Screens, net thread                      |
| `hakurei-login`    | library   | none in the workspace | OIDC sign-in, and the session in the keyring    |
| `hakurei-launcher` | binary    | login                 | Installs, updates and starts the app            |
| `hakurei-downloads` | lib + bin | gameserver           | Gives out the launcher and the app              |
| `hakurei-agent`    | lib + bin | client                | Policies (scripted, random, LLM), stdio gateway |
| `hakurei-playtest` | lib + bin | agent                 | Campaign runs against spawned servers           |

Five rules hold in the manifests today (ADR-0009, ADR-0015):

- `hakurei-core` depends on no other workspace crate at run time. It uses
  `hakurei-content` as a dev-dependency only, and has no async runtime.
- `hakurei-gameserver` depends on no other workspace crate, so the SDK cannot
  learn a rule of the game.
- `hakurei-agent` never links the server or the core at run time, so it sees
  only what a player sees.
- `hakurei-content` needs no pack: the base game stands without `packs/`
  (ADR-0020).
- The app uses `hakurei-core` for geometry and card data, not for simulation.

## 3. Simulation core

`hakurei-core/src/world/` holds the domain. `step` is the only function that
changes a `World`.

| Module         | Responsibility                                               |
| -------------- | ------------------------------------------------------------ |
| `types.rs`     | `World`, `Entity`, `Command`, `Event`, `BossPhases`, `Glyph` |
| `sim.rs`       | `step`: turns, movement, spellcards, escalation, boss phases |
| `grid.rs`      | Coordinates, Chebyshev range, AoE shapes, pathfinding        |
| `character.rs` | Classes, spellcards, AP/MP budgets, factions                 |
| `ai.rs`        | `decide(world, actor) -> Command`, a pure policy             |
| `scenario.rs`  | The `Scenario` type; `hakurei-content` holds the scenarios   |

`World` serializes completely. `hakurei-core/tests/saved_battle.rs` saves and
reloads every scenario after each command and checks that nothing changes.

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

## 4. Server

```mermaid
flowchart LR
    CL["clients"] -->|gRPC| INT["interceptor<br/>rate limit + OIDC"]
    subgraph P["hakurei-server process"]
        INT --> BS["BattleService<br/>battle_service.rs"]
        INT --> LS["LobbyService<br/>lobby.rs"]
        INT --> OS["OverworldService<br/>overworld.rs"]
        INT --> SS["StoryService<br/>story.rs"]
        INT --> SO["SocialService<br/>social.rs"]
        INT --> TR["TradeService<br/>trade_service.rs"]
        INT --> NE["NewsService<br/>news_service.rs"]
        INT --> CO["ContestService<br/>contest_service.rs"]
        INT --> IN["IncidentService<br/>incident_service.rs"]
        INT --> ER["ErrandService<br/>errand_service.rs"]
        INT --> RA["RankService<br/>rank_service.rs"]
        INT --> FE["FeatureService<br/>features.rs"]
        SO --> PO["Post<br/>SDK"]
        BS --> B["Battles<br/>Rooms of the SDK"]
        LS -->|create, claim| B
        B -->|ask| A1["RoomActor"]
        B -->|ask| A2["RoomActor"]
        LS -.->|position| OS
    end
    PO <-->|notify| PG
    B -->|load| PG[("Postgres<br/>optional")]
    A1 -->|save, credit XP| PG
    A2 -->|save, credit XP| PG
```

The SDK's `Cluster` decides whether this server owns a battle. If not, the
service passes the request to the owner, which answers it. `Battles` finds the
actor of a battle by id and loads it from Postgres when it is not in memory. Without a
database, a battle lives only in its actor.

`Post` carries chat to players on any server through Postgres notifications
(ADR-0014).

### The battle actor

Each battle is a room of the SDK, with one `RoomActor` as the only owner of its
state. `battle.rs` holds the battle and its rules around `step`. `battles.rs`
tells the SDK what can be asked of a battle and what follows from it:

| Command      | Effect                                                         | Sent by              |
| ------------ | -------------------------------------------------------------- | -------------------- |
| `Play`       | Checks the caller's seat, runs `step`, saves, publishes        | `BattleService`      |
| `Claim`      | Gives a character to a subject before the first turn           | `SelectCharacter`    |
| `Begin`      | Stops waiting for the creator's group                          | `Begin` RPC          |
| `Leave`      | Hands a player's characters to the one who plays on            | `GiveUp` RPC         |
| `Restart`    | Puts a practice battle back to its start; only the creator may | `Reset` RPC          |

- **Save first.** The actor saves a command before it answers the caller or
  shows subscribers the new world. If the save fails, nothing has changed and
  the caller gets `UNAVAILABLE`.
- **One owner.** Loading a battle raises its revision, and each save names the
  revision it read. If another server has loaded the battle meanwhile, the save
  fails and the actor stops.
- **Restarts.** When the rules panic or a save is uncertain, the actor fails, and
  its supervisor starts it again from the row. A battle that keeps failing rests
  for 30 seconds (ADR-0017).
- **Timer.** After each change, and after loading a battle, the actor asks
  `BattleRules::timer` when the battle acts by itself: `HAKUREI_AI_PACE_MS` later
  for a turn of the AI, or when a wait or a player's turn has taken too long. A
  restart therefore never leaves a battle waiting.
- **Effects.** What a battle changes elsewhere goes through
  `BattleRules::settle`, in the transaction that saves the battle: XP and story
  progress when it ends, and who is tied to it when players start, join or leave.
- **Memory.** A battle without requests or subscribers for 30 minutes leaves
  memory. Rows that nobody touched for 7 days are deleted.

The wire contract is in [netcode.md](../agents/netcode.md).

### Subscriptions

A `Subscribe` stream sends the current snapshot, then the newest one after each
saved change. A slow client skips snapshots instead of falling behind. When the
battle moves to another server, the stream continues from there. Events never
cross the wire (ADR-0007).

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
    World --> Deck: challenge an encounter
    Deck --> World: back
    Deck --> Battle: declare the deck
    Battle --> Battle: play again
    Battle --> World: return, or the battle is lost
```

Pictures and fonts are files beside the program, which `content.rs` reads
(ADR-0018).

The UI thread does no networking. Two OS threads each run their own Tokio
runtime and talk to the UI through unbounded channels:

- `net` plays one battle after another. For each it calls `SelectCharacter`,
  opens `Subscribe`, and forwards commands. It also calls `GetState` every 20
  seconds to detect a dead connection, and drops clicks made without one.
- `world_link` runs from sign-in on. It sends walks, asks every
  second who is near, reads the player's level, and refreshes the sign-in for
  both.

The world screen (`zone_map`, drawn by `zone_art`) walks ahead of the server's
answer and takes the server's position when the two disagree. Long ways are sent
in parts of 12 steps. Only the cells in the window are drawn, around a camera
that follows the player.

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
    participant A as RoomActor
    participant D as Postgres

    UI->>N: Command::Cast
    N->>S: CastSpellcard(battle_id)
    S->>A: Play(subject, command)
    A->>A: check seat, step(world, command)
    A->>D: save if the revision is still mine
    D-->>A: saved
    A-->>N: World, on the Subscribe stream
    A-->>S: accepted
    S-->>N: accepted
    N-->>UI: ProjectionUpdate::Snapshot
```

### Starting or joining a battle

```mermaid
sequenceDiagram
    participant C as Client
    participant L as LobbyService
    participant B as Battles

    C->>L: SelectCharacter(class, deck, spell points, battle_id?)
    L->>L: load the sheet, build the kit
    alt no battle_id
        L->>B: create the battle of the encounter the caller stands at
        B-->>C: entity, new battle_id
    else battle_id of a friend's battle
        L->>B: Claim(subject, class, kit)
        B-->>C: entity, or ALREADY_EXISTS, or FAILED_PRECONDITION once it began
    end
```

The creator commands every player character until a friend takes one over.
Battle ids are random; knowing one is the invitation to watch or to join.
Enemies scale with the creator's level, and get easier in a scenario they keep
losing.

A battle at an encounter can wait up to a minute for the creator's group
(`with_group`). The others see it in `GetGroup` as a call, and join from within
sight of the creator. From then on both are tied to it: they return to it after
a restart and share its result. While two players play, a turn ends by itself
after a minute, or after ten seconds for somebody who let their last turn pass.
The server then plays that turn for them, as `ai.rs` does for an enemy, if another
player on their side still plays.
Who gives up goes back to the shrine, and the other commands both characters.
The deadline is part of the saved state, so a server that takes the battle over
keeps it. Without a database nobody is tied to a battle, so none waits.

`Reset` of a practice battle keeps the kit and enemy level, so a level
gained in a battle applies to the next `SelectCharacter`; losses apply at once.

### Sign-in

The client runs the OIDC authorization-code flow with PKCE in the system browser
and listens on `127.0.0.1` for the redirect. It checks `state` and `nonce`, then
sends the ID token as a bearer token on every RPC. The server verifies the token
against the issuer's JWKS, fetched once at start-up, and uses the `sub` claim as
the subject.

## 8. State and persistence

`DATABASE_URL` turns Postgres on. Without it, everything is in memory. If it is
set and the database cannot be reached, the server does not start.

| State                   | Lives in         | Survives restart | Table                   |
| ----------------------- | ---------------- | ---------------- | ----------------------- |
| Battle: world and seats | `RoomActor`      | Yes              | `battle`                |
| Player positions        | `LocationStore`  | Yes              | `location`              |
| Live servers            | `Cluster`        | Rebuilt          | `node`                  |
| Story progress          | `StoryStore`     | Yes              | `story`                 |
| XP, level, plays        | `SheetStore`     | Yes              | `character_sheet`       |
| Spell-point build       | `SheetStore`     | Yes              | `character_sheet`       |
| Accounts                | `AccountStore`   | Yes              | `account`               |
| Groups                  | `GroupStore`     | Yes              | `party`, `party_member` |
| Friends                 | `FriendStore`    | Yes              | `friendship`            |
| Guilds                  | `GuildStore`     | Yes              | `guild`, `guild_member` |
| Chat                    | `Post`           | Never stored     |                         |
| Blocked players | `BlockStore` | Yes | `block` |
| Reports | `ReportStore` | Needs Postgres | `report` |
| Bags | `BagStore` | Needs Postgres | `inventory` |
| Trades | `TradeStore` | Needs Postgres | `trade`, `trade_side` |
| Recipes | `InventoryStore` | Not wired | `recipe` |
| Market | `MarketStore` | Needs Postgres | `lot` |
| Newspaper and donations | `NewsStore` | Needs Postgres | `first_win`, `duel_count`, `donation` |
| Faction contests | `ContestStore` | Needs Postgres | `support`, `faith` |
| Errands | `ErrandStore` | Needs Postgres | `errand`, `inventory`, `faith` |
| Ranked duels | `RankStore` | Needs Postgres | `rank`, `ranked_wait`, `ranked_duel` |
| Shared incidents | `IncidentStore` | Needs Postgres | `incident_help`, `duel_count` |

A `battle` row holds the complete state and the world the battle started from. A
row that cannot be read is an error for that battle only.

## 9. Configuration, build and deployment

### Server

| Variable or flag              | Default         | Effect                                        |
| ----------------------------- | --------------- | --------------------------------------------- |
| `--addr`                      | `0.0.0.0:50051` | Bind address                                  |
| `--tls-cert`, `--tls-key`     | unset           | Serve TLS; both are required together         |
| `--allow-insecure`            | off             | Allow a public bind in dev mode               |
| `HAKUREI_SCENARIO`            | unset           | Battle to practise away from every encounter  |
| `HAKUREI_AI_PACE_MS`          | `600`           | Pause before each AI turn                     |
| `HAKUREI_MAX_CONCURRENT`      | `1024`          | See [transport-tls.md](../transport-tls.md)   |
| `HAKUREI_RATE_PER_SEC`        | `100000`        | Request rate limit for the whole process      |
| `DATABASE_URL`                | unset           | Postgres; unset means in memory               |
| `HAKUREI_NODE_URL`            | unset           | Where other servers reach this one; see below |
| `GAMESERVER_NODE_URL`         | unset           | The same, set by the operator; it wins        |
| `GAMESERVER_STATUS_ADDR`      | unset           | Tell the operator about this server there     |
| `HAKUREI_DB_CONNECTIONS`      | `16`            | Most connections to Postgres, plus two        |
| `SSO_ISSUER_URL`              | unset           | OIDC issuer                                   |
| `SSO_CLIENT_ID`               | unset           | Expected token audience                       |
| `SSO_FAIL_CLOSED`             | unset           | `1` refuses to start if the JWKS cannot load  |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | unset           | Export traces, metrics and logs. See [observability.md](observability.md) |
| `FLAGD_OFFLINE_FLAG_SOURCE_PATH`, `FLAGD_RESOLVER` | unset | Feature flags; unset means all on. See [feature-flags.md](../feature-flags.md) |

To run more than one server, give all of them the same `DATABASE_URL` and each
one its own `HAKUREI_NODE_URL`, such as `http://10.0.0.7:50051`. A server with a
database but without a node URL believes that it is alone. The connections of
all servers together must stay below the limit of Postgres, which is 100 by
default. On Kubernetes, the
[operator](../../hakurei-gameserver-operator/README.md) sets this up (ADR-0019).

For any server that others can reach, set `SSO_ISSUER_URL`, `SSO_CLIENT_ID` and
`SSO_FAIL_CLOSED=1` together.

Players sign in with their Shikanime Studio account: the issuer is
`https://accounts.shikanime.studio/api/auth` and the client is `hakurei`. The
server accepts ID tokens signed with EdDSA (Ed25519), as those are, or with
RS256. It takes the algorithm from the key of the issuer, never from the token.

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
probes that ask the server's gRPC health service.

Every push to `main` moves the server image's `latest` tag. The nishir cluster
follows that tag from
[shikanime-labs/manifests](https://github.com/shikanime-labs/manifests/tree/main/apps/hakurei),
which holds the manifests that are deployed.

The same push builds the image of the download server, with the client for
Windows, macOS and Linux and its art inside (ADR-0018).

CI runs `nix flake check` (pre-commit hooks and formatting), builds the Nix
packages, builds the app on Windows, macOS and Linux, and runs `cargo test`
against Postgres for every other crate (`.github/workflows/test.yaml`). The
desktop client's own tests run only locally (see
[getting-started.md](../getting-started.md)).

## 10. ADRs compared with the code

| ADR                                                            | State today                                                                           |
| -------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| [001](../adr/001-single-universe.md) single universe           | Holds. Postgres owns players and zones (ADR-0011).                                    |
| [002](../adr/002-dofus-baseline.md) Dofus baseline             | Holds.                                                                                |
| [003](../adr/003-kameo-actors.md) Kameo actors                 | Holds.                                                                                |
| [004](../adr/004-postgres-sqlx.md) Postgres                    | Holds. Every battle is saved after each command.                                      |
| [005](../adr/005-transport-crates.md) transport                | Tonic holds. The Bevy half is superseded by 0008.                                     |
| [0006](../adr/0006-auth-interceptor.md) interceptor            | Holds. The service it calls `WorldService` is now `BattleService`.                    |
| [0007](../adr/0007-battle-service-rpcs.md) state RPCs          | Holds.                                                                                |
| [0008](../adr/0008-gpui-client.md) gpui                        | Holds, except that the board uses gpui 2D elements instead of a custom wgpu renderer. |
| [0009](../adr/0009-workspace-layering.md) layering             | Holds.                                                                                |
| [0010](../adr/0010-per-battle-actors.md) battle actors         | Holds.                                                                                |
| [0011](../adr/0011-battle-ownership.md) ownership              | Holds.                                                                                |
| [0012](../adr/0012-declared-spellcards.md) declared spellcards | Implemented.                                                                          |
| [0014](../adr/0014-events-between-players.md) player events    | Holds for chat.                                                                       |
| [0015](../adr/0015-game-server-sdk.md) game server SDK         | Holds. Names, groups and the shared world are not in the SDK.                         |
| [0016](../adr/0016-feature-flags.md) feature flags | Holds. |
| [0017](../adr/0017-fault-tolerance.md) fault tolerance         | Implemented.                                                                          |
| [0018](../adr/0018-downloads.md) downloads                      | Implemented, not on the cluster yet.                                                  |
| [0019](../adr/0019-game-server-operator.md) operator            | Implemented, not deployed yet.                                                        |

## 11. Known gaps

These are places where the code does not yet do what its design intends. They
are listed so nobody mistakes them for features.

1. **Servers do not encrypt their calls to each other.** `HAKUREI_NODE_URL` does
   not work together with `--tls-cert`.
2. **Connections do not spread by themselves.** Battles move to a new server at
   once, but a client stays connected to the server it first reached.
3. **The Kubernetes overlays do not start.** The image binds a public address
   and the overlays set neither SSO nor `--allow-insecure`, so the server exits.
   The deployment also names a different image from the one Skaffold builds.
4. **Some modules have no caller outside tests.** These are the economy stores,
   campaign progress, encounter templates, Meiling and the vision policy.
5. **A shared battle has the enemies of its creator's level.** A friend of a much
   higher or lower level makes it easier or harder.
