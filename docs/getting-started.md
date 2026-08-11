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
authoritative world state, serves `Watch` / `Apply` / `Keepalive` RPCs.

**Run (dev mode, no database):**

```sh
cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

**Run with Postgres persistence (ADR-004):**

```sh
DATABASE_URL=postgres://user:pass@localhost:5432/hakurei \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

- `--addr` — gRPC bind address (default `0.0.0.0:50051`)
- `DATABASE_URL` — Postgres URL; omit for in-memory mode

### 2. Client (`hakurei-app`)

Bevy 2D thin-client (ADR-005). Connects to the server over gRPC, renders the
isometric grid, entity sprites, HP bars, range/move highlights, and AP/MP HUD.

**Run:**

```sh
cargo run -p hakurei-app
```

- `HAKUREI_SERVER` — server gRPC endpoint (default `http://127.0.0.1:50051`)

**Controls** (player controls Hakurei + Forest of Magic entities; Youkai
Mountain entities are driven by the server AI):

- Mouse hover — highlights reachable cells (green) or spell range (yellow)
- Left-click — move the active entity along a BFS path, or cast the selected
  spellcard at the hovered cell; right-click deselects
- Spellbook buttons (bottom bar) or `1` / `2` / `3` — select a spellcard (`Esc`
  / `0` deselects)
- `WASD` / Arrow keys — pan the camera
- Mouse wheel — zoom toward the cursor
- `F` — toggle camera follow of the active unit
- `Space` — end turn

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
  cargo test -p hakurei-server --test e2e_watch
```

Full workspace test (includes e2e — restart server first):

```sh
cargo test --workspace
```

## Full stack — quick start

```sh
# Terminal 1: server
cargo run -p hakurei-server -- --addr 127.0.0.1:50051

# Terminal 2: client
cargo run -p hakurei-app
```

The client window opens, connects to the server, and renders the 10×10 isometric
grid with a 2v2 skirmish: Reimu + Marisa (player) vs two Cirnos (server AI).
