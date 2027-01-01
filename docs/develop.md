# Develop Hakurei

Run every part of the game on your computer, change it, and test it.

## Set up your computer

Install:

- [Git](https://git-scm.com)
- [Nix](https://nixos.org), with flakes enabled
- [direnv](https://direnv.net), which loads the tools when you enter the folder.
  It's optional.

Then get the code and its tools: Rust, `protoc`, the formatters and the Git hooks.

```sh
git clone https://github.com/shikanime-studio/hakurei
cd hakurei
direnv allow
```

Without direnv, run `nix develop --no-pure-eval` each time instead.

Optional: without Nix, install Rust, `protobuf-compiler`, and on Linux the
packages that the game needs to be built: `libxkbcommon-x11-dev`,
`libx11-xcb-dev` and `libfontconfig-dev`.

## Run the server

```sh
cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

It keeps everything in memory, and forgets it when it stops. With Postgres, it
saves each command:

```sh
DATABASE_URL=postgres://user:pass@localhost:5432/hakurei \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

Bags, trades, the market, errands, the newspaper, faith and sparring need one. All
variables are in [Settings](settings.md).

## Run the game

In a second terminal:

```sh
cargo run -p hakurei-app
```

It asks the server at `http://127.0.0.1:50051`, or the one in `HAKUREI_SERVER`.
[Keys and commands](guide/reference.md) says how to play.

To play one duel at once, without the way there, start the server with its name:

```sh
HAKUREI_SCENARIO=misty_lake \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

## Run the game without a screen

To take screenshots in a container, the game needs a Vulkan driver, and a window
manager. Without one its window stays black.

```sh
sudo apt-get install xvfb openbox imagemagick mesa-vulkan-drivers
Xvfb :7 -screen 0 1280x800x24 &
export DISPLAY=:7
openbox &
cargo run -p hakurei-app &
import -window root shot.png   # ImageMagick
```

## Let an agent play

`hakurei-agent` joins a duel as a player would. When you join a duel, the game
prints `net: joined battle <id>`:

```sh
cargo run -p hakurei-agent -- run --battle <id>
```

Without `--battle` it starts one of its own, which needs a server with
`HAKUREI_SCENARIO`.

## Run several servers

They share the players and duels of one database
([ADR-0011](adr/0011-battle-ownership.md)). The game can connect to either one.

```sh
export DATABASE_URL=postgres://user:pass@localhost:5432/hakurei
HAKUREI_NODE_URL=http://127.0.0.1:50051 \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50051
# In a second terminal, with the same DATABASE_URL:
HAKUREI_NODE_URL=http://127.0.0.1:50052 \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50052
```

## Run the launcher

Players get the game through a launcher and a download server
([ADR-0018](adr/0018-downloads.md)). To try both on Linux, put a release together
and serve it without a sign-in:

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
```

Then install from it, in a second terminal:

```sh
curl -fsSL http://127.0.0.1:8080/install.sh |
  HAKUREI_SITE=http://127.0.0.1:8080 sh
```

## Test it

```sh
cargo test -p hakurei-core                     # one crate
cargo test --workspace                         # all that needs no database
DATABASE_URL=postgres://user:pass@localhost:5432/hakurei_test \
  cargo test -p hakurei-server -- --include-ignored
nix flake check --no-pure-eval                 # as GitHub does: format and hooks
```

Tests start their own server. Those that need Postgres are marked `ignored`. They
use new players and duels, so any database for development will do. Some start
several servers, and stop or freeze one during a duel.

The operator's need a Kubernetes cluster that was made for them, such as one from
`kind create cluster`. They use the current context of `kubectl`.

GitHub runs all of these, except those of the game itself. Run them yourself after
a change of `hakurei-app`: `cargo test -p hakurei-app`.

## Source map

| Path                             | What it holds                                      |
| -------------------------------- | -------------------------------------------------- |
| `hakurei-core/src/world/sim.rs`  | `step`: every rule of a duel                       |
| `hakurei-core/src/world/ai.rs`   | what the computer does in its turn                 |
| `hakurei-core/src/progression.rs` | experience, levels, spell points                  |
| `hakurei-content/src/`           | the land, the duels, items and errands             |
| `packs/`                         | people, duels and chapters, as data                |
| `pack-scripts/`                  | the scripts of packs, in Rust                      |
| `hakurei-proto/proto/`           | the contract between client and server             |
| `hakurei-server/src/bootstrap.rs` | puts the server together, and reads the settings  |
| `hakurei-server/src/battles.rs`  | duels as rooms, and what they change elsewhere     |
| `hakurei-server/migrations/`     | the tables                                         |
| `hakurei-gameserver/src/`        | rooms, ownership, sign-in, telemetry               |
| `hakurei-app/src/main.rs`        | starts the game, and lists its modules             |
| `hakurei-app/src/shell.rs`       | its screens and keys                               |
| `hakurei-app/art/`               | the scripts that draw people, plants and buildings |
| `manifests/`                     | how it runs on Kubernetes                          |
| `.agents/skills/`                | each kind of change, step by step                  |

Each crate says more in its `README.md` or its `AGENTS.md`.

## Known pitfalls

- **The land is in the server and in the game.** When it, a pack or `world.proto`
  changes, restart both.
- **A migration never changes** once it's on `main`. Servers refuse to start.
- **A new migration isn't seen** until `hakurei-server/src/db.rs` is compiled again.
- **`libc` stays below 0.2.190** in `Cargo.lock`. The game can't be built with newer
  ones.
- **Two games at once** need two players, and without sign-in everybody is `dev`.
  Use an agent as the second one: `--subject friend`.

## What's next

- [Architecture](design/architecture.md)
- [Make a change](contributing/README.md)
