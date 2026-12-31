# Hakurei

Single-universe Touhou MMO with Dofus-like tactical combat. A deterministic
turn-based battle sim (`hakurei-core`), an authoritative gRPC server with an AI
driver (`hakurei-server`), and a gpui desktop client (`hakurei-app`).

![status: playable 2v2 skirmish](https://img.shields.io/badge/status-playable%202v2%20skirmish-2ea44f)

## Features

- **Deterministic sim** — `step(seed, command)` is pure and identical across
  runs; illegal commands are rejected with no state change (ADR-002).
- **Turn engine** — per-turn AP/MP budgets; spellcards cost AP, movement costs
  MP (ADR-002, Dofus combat model).
- **Tactical grid + spellcards** — 10×10 isometric grid, Chebyshev range,
  single/cross/radius AoE; Reimu, Marisa, and Cirno kits.
- **Authoritative server** — one Kameo actor per battle behind Tonic gRPC
  (ADR-0010), every command saved to Postgres when configured (ADR-004),
  server-side AI for the enemies. Add servers to add capacity (ADR-0011).
- **Thin gpui client** — renders full snapshots from the `Subscribe` stream
  (ADR-0007, ADR-0008): scrolling world, deck picker, isometric board, turn
  strip, battle hand, "Play again".

## Play

Open the download server in a browser and take the installer for Windows, or
paste the line it shows into a terminal on macOS or Linux. The launcher signs you
in, downloads the game, and keeps it up to date
([ADR-0018](docs/adr/0018-downloads.md)).

## Quick start

```sh
# Terminal 1: server (in-memory mode)
cargo run -p hakurei-server -- --addr 127.0.0.1:50051

# Terminal 2: client
cargo run -p hakurei-app
```

Requires the dev shell for all dependencies:

```sh
direnv allow   # or: nix develop --no-pure-eval
```

### Controls

| Input                            | Action                                |
| -------------------------------- | ------------------------------------- |
| Click a highlighted board cell   | Move the active unit there            |
| Click a card or press its number | Pick the card up, then click a target |
| Point at a unit                  | See its health and cards              |
| Space                            | End the turn, or go on in a dialogue  |
| F                                | Talk or duel where you stand          |
| C, K, M, J, H                    | Character, cards, map, journal, help  |
| Esc                              | Put a card back, close, or the menu   |

You control Reimu + Marisa; the two Cirnos are played by the server AI. After a
battle ends, **Fight again** starts another one.

## Repo layout

| Crate              | Role                                                 |
| ------------------ | ---------------------------------------------------- |
| `hakurei-core`     | Pure deterministic simulation library (no binary)    |
| `hakurei-content`  | Scenarios, zones, campaign and tier scaling data     |
| `hakurei-proto`    | The gRPC schema and the types generated from it      |
| `hakurei-gameserver` | Game server SDK: saved rooms on any number of nodes |
| `hakurei-gameserver-operator` | Kubernetes operator that runs clusters of SDK servers |
| `hakurei-server`   | Hakurei's gRPC services and battles, on the SDK      |
| `hakurei-client`   | Headless gRPC client shared by the app and the agent |
| `hakurei-app`      | gpui desktop client                                  |
| `hakurei-login`    | OIDC sign-in of the app and the launcher             |
| `hakurei-launcher` | What players install: downloads and starts the app   |
| `hakurei-downloads` | Download server for the launcher and the game       |
| `hakurei-agent`    | Autonomous player and stdin/stdout gateway           |
| `hakurei-playtest` | Match runner and critique built on the agent         |

Start with [docs/design/architecture.md](docs/design/architecture.md), which
describes the system as built. Other design docs live in `docs/design/` (data
model, characters, roadmap, QA/KPIs), and decisions in `docs/adr/`. Agent
workflow docs are in `docs/agents/`. To switch a feature off while the game runs,
see [docs/feature-flags.md](docs/feature-flags.md).

## Tests

```sh
cargo test --workspace                            # everything without a database
DATABASE_URL=postgres://... \
  cargo test -p hakurei-server -- --include-ignored  # with the Postgres tests
nix flake check --impure                          # flake checks + pre-commit
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) — dev environment, commit style (DCO +
`Signed-off-by:`), PR workflow, and the docs/agents pipeline.

## License

[Business Source License 1.1](LICENSE) © Shikanime Deva — production use
requires a commercial license until the Change Date (2030-10-18), then
Apache-2.0 (or GPL-2.0-or-later) applies. Touhou Project is © ZUN / Team
Shanghai Alice; this project is an unofficial fan work.
