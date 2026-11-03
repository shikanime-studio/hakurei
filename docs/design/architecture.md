# Technical Architecture

> Authoritative world simulation for a single-universe Touhou MMO with
> Dofus-like tactical combat. Derived from spec issue \#1, build-out
> issues \#2–\#5, and ADRs \#001–\#006. Diagrams are Mermaid (render on
> GitHub).

## 1. Overview

One shared Gensokyo (**ADR-001**: single authoritative world sim, no sharding)
driven by a pure, deterministic core:
`step(state, command) -> (state, Vec<Event>)`. Combat is a Dofus reskin
(**ADR-002**): turn-based, isometric tactical grid, AP/MP economy, spellcards as
abilities. Clients are thin viewers; the server owns all state. Telemetry
(**obs.rs**) is wired as a first-class concern (see `observability.md`).

## 2. Crate topology (schema)

```mermaid
flowchart TB
    subgraph WS["workspace"]
        subgraph CORE["hakurei-core"]
            SIM["world/sim.rs<br/>pure step() seam"]
            AI["world/ai.rs<br/>pure decide() policy"]
            ACTOR["world/actor.rs<br/>Kameo WorldActor + event broadcast"]
            OWN["world/ownership.rs<br/>Owner registry (#15)"]
        end
        subgraph SRV["hakurei-server"]
            WIMPL["world_impl.rs<br/>WorldService (tonic facade)"]
            LOBBY["lobby.rs<br/>LobbyService (#20)"]
            BOOT["bootstrap.rs<br/>serve() + AuthInterceptor (ADR-0006)"]
            SAI["ai.rs<br/>server-side AI driver"]
            AUTH["auth.rs<br/>JWKS validator"]
            OBS["obs.rs<br/>tracing + OTel"]
            PERS["persistence.rs<br/>sqlx/Postgres (deferred, ADR-004)"]
        end
        subgraph APP["hakurei-app (Bevy)"]
            MAIN["main.rs<br/>states + app assembly"]
            NET["net.rs<br/>bg tokio gRPC client"]
            AUTHAPP["auth.rs<br/>OIDC + PKCE + refresh"]
            UI["auth_screen.rs / char_select.rs"]
            TOUCH["touch.rs<br/>touch -> board"]
        end
    end
    SIM --> ACTOR
    OWN --> ACTOR
    AI --> SIM
    ACTOR -->|"ActorRef"| WIMPL
    ACTOR -->|"(tick, Event) broadcast"| SAI
    WIMPL -->|"events"| OBS
    BOOT -->|"interceptor"| WIMPL
    BOOT --> LOBBY
    WIMPL -->|"gRPC Watch/Apply/Lobby RPCs"| NET
    NET -->|"projection deltas via channel"| MAIN
    MAIN --> UI
    MAIN --> TOUCH
    AUTHAPP -->|"id_token"| NET
```

Crates: `hakurei-core` (domain + actors), `hakurei-server` (Tonic gRPC,
ADR-005), `hakurei-app` (Bevy thin client). The presence subsystem was cut in
issue #16. Server modules reflect the post-#18 split; ownership and lobby are
issues #15/#20; the auth interceptor is ADR-0006.

## 3. Runtime — server model

```mermaid
flowchart LR
    subgraph SRV["hakurei-server process"]
        GW["tonic Server<br/>(auth interceptor)"]
        WS["WorldService"]
        ACT["WorldActor<br/>(kameo)"]
        BR["broadcast&lt;Event&gt;"]
        AI_D["AI driver task"]
        MET["obs::metrics()<br/>OTel counters"]
        subgraph WS
            KEEP["Keepalive"]
            APPLY["Apply"]
            WATCH["Watch (stream)"]
            RESET["Reset"]
        end
    end
    CL["client"] -->|"Keepalive/Apply/Reset"| GW
    CL -->|"Watch stream"| GW
    GW --> WS
    WS -->|"ask"| ACT
    ACT -->|"events"| BR
    AI_D -->|"subscribe + Apply"| ACT
    WS -->|"spans"| MET
```

- Authoritative state lives in the Kameo `WorldActor` inside `hakurei-core`
  (ADR-003). The server holds `ActorRef<WorldActor>`; `ask(Snapshot)` for
  read-only RPCs, `ask(Apply)` wraps a `Command` and returns `Event` deltas.
- Deltas fan out via `broadcast::Sender<Event>`; each `Watch` subscriber gets a
  snapshot then live events.
- A background `spawn_ai_driver` task plays AI factions through the same `Apply`
  seam as a human client.

## 4. Runtime — client model

```mermaid
flowchart LR
    subgraph APP["hakurei-app"]
        subgraph TK["bg tokio thread"]
            NET["net.rs<br/>gRPC conn + reconnects"]
        end
        subgraph BEV["Bevy app"]
            MAIN["systems<br/>(drain_updates, input)"]
            PROJ["WorldProjection<br/>(read-only)"]
            CAM["GameCamera"]
            ST["AppState machine"]
        end
    end
    SRV["hakurei-server"] -->|"Watch snapshot + events"| NET
    NET -->|"ProjectionUpdate"| MAIN
    NET <-->|"Apply (Move/Cast/EndTurn)"| SRV
    MAIN --> PROJ
    MAIN --> CAM
    ST --> MAIN
```

- The client holds a **read-only projection** rebuilt from `Watch` deltas; it
  never holds authoritative state. A background tokio runtime owns the gRPC
  connection and talks to Bevy via channels (`NetCommands`, `NetUpdates`,
  `ResetCommands`, `LoginRx/Tx`).
- The net task is reused across instance re-entries (spawned once from
  `PendingNet` on first battle entry; `Return to World` resets + reconnects).

### Client state machine

```mermaid
stateDiagram-v2
    [*] --> Login
    Login --> CharacterSelect: sign-in / dev guest
    CharacterSelect --> World: pick Reimu/Marisa
    World --> Battle: Enter Battle (spawn net task)
    Battle --> World: Return to World (reset + reconnect)
    CharacterSelect --> CharacterSelect: (re-pick)
```

`World` and battle panels are `StateScoped` (auto-despawn on state exit). Dev
mode (`SSO_ISSUER_URL` unset) inserts `CharacterSelect` directly as a guest.

## 5. The `step` seam (the only testable invariant)

> `step(state, command) -> (state, Vec<Event>)`: pure data + a contract that is
> deterministic (same input -> same output). No behavior beyond threading state
> through.

- Illegal command returns **unchanged state + `Event::Rejected`**.
- Same `(seed, command)` always yields identical `(state, events)` (ADR-002
  invariant, issue #1).
- `ai::decide` is a pure policy over the same `World` type, so enemy behaviour
  is unit-testable without a server.

## 6. Sequence — battle command round-trip

```mermaid
sequenceDiagram
    participant U as User
    participant B as Bevy (client)
    participant N as net.rs (bg task)
    participant S as WorldService (server)
    participant A as WorldActor (kameo)
    participant BR as broadcast
    participant W as Watch stream
    participant P as WorldProjection

    U->>B: tap/click a reachable cell
    B->>N: NetCommands::send(Move)
    N->>S: Apply{command}
    S->>A: ask(Apply)
    A-->>S: Vec<Event> (Moved, ...)
    S->>BR: broadcast events
    A->>W: (live event pushed to subscriber)
    W-->>N: WatchResponse::Event
    N->>P: ProjectionUpdate::Event
    P-->>B: move sprite, highlight clear
    S-->>N: ApplyResponse
```

The AI driver is a parallel subscriber/actor: it `Subscribe`s to events, and on
an AI turn asks the actor for a snapshot, runs `ai::decide`, and applies the
command via the same `Apply` seam.

## 7. Sequence — OIDC sign-in (RFC 8252 loopback)

```mermaid
sequenceDiagram
    participant U as User
    participant C as Client auth.rs
    participant IdP as IdP (dex)
    participant B as Bevy Login screen
    participant S as Server (JWKS gate)

    C->>IdP: GET /.well-known/openid-configuration
    IdP-->>C: authorization + token endpoints
    C->>C: PKCE verifier/challenge, state, nonce
    C->>U: open browser at authorize URL
    U->>IdP: authenticate + consent
    IdP->>C: redirect 127.0.0.1:port/callback?code&state
    C->>C: verify state (CSRF), read code
    C->>IdP: POST /token (code + verifier)
    IdP-->>C: id_token
    C-->>B: AuthSession{id_token, sub, display_name}
    B-->>U: Signed in as {name}
    Note over C,S: every gRPC call attaches Bearer id_token
    S->>S: verify signature against IdP JWKS
```

Dev mode (no `SSO_ISSUER_URL`) runs a local guest and skips this entirely.

## 8. Sequence — telemetry pipeline

```mermaid
sequenceDiagram
    participant H as RPC handler / AI driver
    participant T as tracing (subscriber)
    participant F as fmt layer (console)
    participant O as OTel layer
    participant C as otel-collector

    H->>T: tracing::info_span! / event
    T->>F: formatted log line (always)
    T->>O: span/event (only if OTLP configured)
    O->>C: OTLP export (gRPC, batch)
    H->>T: metrics counter .add()
    T->>O: periodic OTel metrics
    O->>C: OTLP metrics
```

Enabled by `OTEL_EXPORTER_OTLP_ENDPOINT` (see `observability.md`); without it
the OTel layer is omitted and only console logging runs.

## 9. Input handling (touch + mouse)

```mermaid
flowchart LR
    IN["Bevy input"] --> M["mouse (ButtonInput)"]
    IN --> T["touch (Touches)"]
    M --> BOARD["mouse_and_highlights"]
    T --> UI["ui_focus_system (buttons)"]
    T -->|"tap"| TC["touch.rs TouchClicks"]
    TC --> BOARD
    T -->|"drag/pinch"| CAM["camera_input"]
    BOARD -->|"Apply"| NET["net.rs"]
```

UI buttons react to touch natively (Bevy `ui_focus_system`); `touch.rs` bridges
board taps into `mouse_and_highlights`, and `camera_input` handles one-finger
pan + two-finger pinch. Winit's synthesized mouse clicks are suppressed while a
touch is active (each tap fires once).

## 10. ADR cross-reference

- **ADR-001:** Single authoritative world sim, no sharding — Accepted.
- **ADR-002:** Dofus mechanical baseline — Accepted.
- **ADR-003:** Authoritative sim = Kameo actor cluster — Accepted.
- **ADR-004:** Persistence = Postgres via sqlx — Accepted, **deferred**.
- **ADR-005:** Transport crates: Bevy + Tonic — Accepted.
- **ADR-006:** OIDC (dex) as identity — see `docs/agents/domain.md`.

## Ceilings (`ponytail:`)

- **Single `World` actor** (ADR-001). Upgrade: zone-based sharding.
- **No persistence** (ADR-004 deferred). World resets on restart.
- **No client prediction.** Spell resolution stays server-authoritative.
- **Events rebuild the projection client-side.** `Moved`/`Damage`/
  `TurnEnded`/`Stepped` applied; `SpellCast` renders an expanding VFX ring,
  `StatusApplied::Frozen` tints blue, `Rejected` flashes red.
- **Client OTLP export not wired** (server is the authoritative data path). Add
  device-side traces when you want client crash/UX telemetry.
