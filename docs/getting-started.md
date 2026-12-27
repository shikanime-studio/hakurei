# Getting Started

How to build and run each component of the Hakurei stack.

## Prerequisites

Enter the dev shell first — it provides Cargo, Rust toolchain, and all build
dependencies:

```sh
direnv allow   # or: nix develop
```

## Components

### 1. Server (`hakurei-server`)

Tonic gRPC server wrapping a Kameo `WorldActor` (ADR-003). Holds the
authoritative world state and serves `BattleService`, `LobbyService` and
`OverworldService` (see [netcode.md](agents/netcode.md)).

**Run (dev mode, no database):**

```sh
cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

**Run with Postgres persistence (ADR-004):**

```sh
DATABASE_URL=postgres://user:pass@localhost:5432/hakurei \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

- `--addr` — gRPC bind address (default `0.0.0.0:50051`, which needs SSO or
  `--allow-insecure`)
- `DATABASE_URL` — Postgres URL; omit for in-memory mode

### 2. Client (`hakurei-app`)

gpui 2D thin-client (ADR-0008). Connects to the server over gRPC, renders the
board grid, entity markers, HP labels, and the AP/MP HUD.

**Run:**

```sh
cargo run -p hakurei-app
```

- `HAKUREI_SERVER` — server gRPC endpoint (default `http://127.0.0.1:50051`)

**Controls** (player controls Hakurei + Forest of Magic entities; Youkai
Mountain entities are driven by the server AI):

- Click a highlighted board cell to move the active entity. Only adjacent cells
  are accepted today.
- Click a card in the hand, then a board cell, to cast.
- **End turn** ends the turn. **?** opens the in-game help.

The client currently stops at the prelude screen; see the
[known gaps](design/architecture.md#11-known-gaps).

### 3. Core (`hakurei-core`)

Pure deterministic simulation library — no binary. Tested in-process:

```sh
cargo test -p hakurei-core
```

## Tests

Unit + integration tests (no server required):

```sh
cargo test --workspace --exclude hakurei-server
```

E2E test (requires a **fresh** server instance — state is mutable):

```sh
# Terminal 1: start server
cargo run -p hakurei-server -- --addr 127.0.0.1:50051

# Terminal 2: run e2e
HAKUREI_TEST_ADDR=http://127.0.0.1:50051 \
  cargo test -p hakurei-server --test e2e_battle
```

The live-server tests (`e2e_battle`, `playtest`, `critic`) skip and still pass
when `HAKUREI_TEST_ADDR` is unset. The Postgres tests do the same when
`DATABASE_URL` is unset.

Server tests without a live server:

```sh
cargo test -p hakurei-server
```

## Full stack — quick start

```sh
# Terminal 1: server
cargo run -p hakurei-server -- --addr 127.0.0.1:50051

# Terminal 2: client
cargo run -p hakurei-app
```

The client window opens on the prelude screen. The default encounter is a 10×10
2v2 skirmish: Reimu + Marisa (player) vs two Cirnos (server AI).
