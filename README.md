# Hakurei

Single-universe Touhou MMO with Dofus-like tactical combat. A deterministic
turn-based battle sim (`hakurei-core`), an authoritative gRPC server with an AI
driver (`hakurei-server`), and a Bevy tactical-RPG client (`hakurei-app`).

![status: playable 2v2 skirmish](https://img.shields.io/badge/status-playable%202v2%20skirmish-2ea44f)

## Features

- **Deterministic sim** — `step(seed, command)` is pure and identical across
  runs; illegal commands are rejected with no state change (ADR-002).
- **Turn engine** — per-turn AP/MP budgets; spellcards cost AP, movement costs
  MP (ADR-002, Dofus combat model).
- **Tactical grid + spellcards** — 10×10 isometric grid, Chebyshev range,
  single/cross/radius AoE; Reimu, Marisa, and Cirno kits.
- **Authoritative server** — Kameo `WorldActor` behind Tonic gRPC, optional
  Postgres checkpoints (ADR-004), server-side AI for Youkai Mountain.
- **Thin Bevy client** — read-only projection driven by Watch deltas (ADR-005):
  pan/zoom/follow camera, unit panel, spellbook bar, turn strip, damage popups,
  winner overlay, "Play Again".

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

| Input                           | Action                                         |
| ------------------------------- | ---------------------------------------------- |
| Left-click                      | Move (BFS path) or cast the selected spellcard |
| Right-click / `Esc` / `0`       | Deselect spellcard                             |
| Spellbook buttons / `1` `2` `3` | Select spellcard                               |
| `WASD` / arrow keys             | Pan camera                                     |
| Mouse wheel                     | Zoom toward cursor                             |
| `F`                             | Toggle camera follow of the active unit        |
| `Space`                         | End turn                                       |

You control Reimu + Marisa; the two Cirnos are played by the server AI. After a
battle ends, click **Play Again** to restart the skirmish.

## Repo layout

| Crate            | Role                                                    |
| ---------------- | ------------------------------------------------------- |
| `hakurei-core`   | Pure deterministic simulation library (no binary)       |
| `hakurei-server` | Tonic gRPC server wrapping the `WorldActor` + AI driver |
| `hakurei-app`    | Bevy 2D thin client                                     |

Design docs live in `docs/design/` (architecture, data model, characters,
roadmap, QA/KPIs). Agent workflow docs in `docs/agents/`.

## Tests

```sh
cargo test --workspace --exclude hakurei-server   # unit + integration
cargo test -p hakurei-server --test e2e_watch     # e2e (needs a live server)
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
