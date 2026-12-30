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
- `HAKUREI_SCENARIO` — a scenario that players can practise anywhere, such as
  `skirmish`. `hakurei-agent` needs it to start battles, because it does not
  walk to an encounter.
- `DATABASE_URL` — Postgres URL; omit for in-memory mode. The server waits
  a minute for it, and then exits.
- `FLAGD_OFFLINE_FLAG_SOURCE_PATH` — a file of feature flags, such as
  `manifests/base/flags.json`. The server follows changes to it
  ([feature-flags.md](feature-flags.md)). Omit it to have every feature on.
- `HAKUREI_PACKS` — a folder with [content packs](content-packs.md) (default: the
  one in this repository). The client reads it too.

**Run several servers together (ADR-0011):**

```sh
export DATABASE_URL=postgres://user:pass@localhost:5432/hakurei
HAKUREI_NODE_URL=http://127.0.0.1:50051 \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50051
# In a second terminal, with the same DATABASE_URL:
HAKUREI_NODE_URL=http://127.0.0.1:50052 \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50052
```

Clients can connect to either one.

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

- Click a blue board cell to walk there. The client finds the way around other
  characters.
- Click a card in the hand or press its number, then click a board cell, to
  cast.
- **Space** ends the turn. **H** opens the in-game help, and the README lists
  the other keys.

On joining, the client prints `net: joined battle <id>`; an agent joins the same
battle with `--battle <id>`.

**Run without a screen** (screenshots in a container): the client needs a Vulkan
driver and a window manager, or its window stays black.

```sh
Xvfb :7 -screen 0 1280x800x24 &
export DISPLAY=:7
openbox &
cargo run -p hakurei-app &
import -window root shot.png   # ImageMagick
```

On Ubuntu the packages are `xvfb openbox imagemagick mesa-vulkan-drivers`, plus
`libxkbcommon-x11-dev libx11-xcb-dev libfontconfig-dev protobuf-compiler` to
build.

### 3. Launcher and download server

Players get the client this way (ADR-0018). To try it, lay out a release and
serve it without a sign-in:

```sh
cargo build --release -p hakurei-app -p hakurei-launcher \
  --features hakurei-launcher/window
mkdir -p release/linux-x86_64
cp target/release/hakurei-app release/linux-x86_64/game
cp target/release/hakurei release/linux-x86_64/launcher
cp hakurei-launcher/installer/install.sh release/linux-x86_64/installer
cp -r hakurei-app/assets/content release/content
cp -r packs release/content/packs
echo dev >release/version
cargo run -p hakurei-downloads -- --release release

curl -fsSL http://127.0.0.1:8080/install.sh |
  HAKUREI_SITE=http://127.0.0.1:8080 sh
```

- `SSO_ISSUER_URL`, `SSO_CLIENT_ID` and `SSO_SCOPES` make the server ask for a
  sign-in. They are the same as for the game server.
- `HAKUREI_SERVER` is the game server that the launcher tells the client.

### 4. Core (`hakurei-core`)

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
and battles, or a schema of their own, so any development database will do. Some
of them start several real servers, and kill or freeze one during a battle:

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
