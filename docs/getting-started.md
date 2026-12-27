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

Tonic gRPC server with one Kameo actor per battle (ADR-0010). Holds the
authoritative state and serves `BattleService`, `LobbyService` and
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
- `DATABASE_URL` — Postgres URL; omit for in-memory mode. The server does not
  start if it is set and unreachable.

### 2. Client (`hakurei-app`)

gpui 2D thin-client (ADR-0008). Connects to the server over gRPC, renders the
board grid, entity markers, HP labels, and the AP/MP HUD.

**Run:**

```sh
cargo run -p hakurei-app
```

- `HAKUREI_SERVER` — server gRPC endpoint (default `http://127.0.0.1:50051`). An
  `https://` address uses TLS and needs a certificate from a public authority.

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

Everything that needs no database. Tests that need a server start their own:

```sh
cargo test --workspace
```

The tests that need Postgres are marked `ignored`. They use new random players
and battles, so any development database will do. One of them kills a real
server several times during a battle:

```sh
DATABASE_URL=postgres://user:pass@localhost:5432/hakurei_test \
  cargo test -p hakurei-server -- --include-ignored
```

CI runs both for every crate except the desktop client.

## Full stack — quick start

```sh
# Terminal 1: server
cargo run -p hakurei-server -- --addr 127.0.0.1:50051

# Terminal 2: client
cargo run -p hakurei-app
```

The client window opens on the prelude screen. The default encounter is a 10×10
2v2 skirmish: Reimu + Marisa (player) vs two Cirnos (server AI).
