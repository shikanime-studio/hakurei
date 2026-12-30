# Domain

Single-context repository: one Cargo workspace with nine crates.

## Stack

- **Language:** Rust (edition 2024; `hakurei-agent` and `hakurei-playtest` use
  2021).
- **Client UI:** gpui 0.2 in `hakurei-app` (ADR-0008; Bevy fully removed).
- **Developer environment:** Nix flakes + devenv (bootstrapped from
  `shikanime-labs/devlib`, `default` template).
- **Build/format:** `nix fmt`, `nix flake check --no-pure-eval` (local verify).

## Architecture notes

- The system as built is described in
  [architecture.md](../design/architecture.md), with the types in
  [data-model.md](../design/data-model.md) and the wire contract in
  [netcode.md](netcode.md).
- All combat rules go through `hakurei_core::world::step`. Do not change a
  `World` anywhere else.

## Glossary

- **Gensokyo** — the shared game world (the "single universe").
- **Spellcard** — an equippable ability; the Dofus-equivalent of a "spell".
- **AP / MP** — Action Points / Movement Points spent per combat turn.
- **Tactical grid** — the isometric combat board a battle is fought on.
- **Character** — a Touhou figure (Reimu, Marisa, …) acting as a Dofus-style
  class with its own spell set.
- **PvM / PvP** — youkai-boss dungeons vs. faction-vs-faction combat.

## ADRs

Architecture decisions are recorded as individual files under `docs/adr/`:

- `docs/adr/000-bootstrapping.md` — ADR-000: bootstrapped from devlib `default`,
  GitHub Issues tracker, Rust edition 2024.
- `docs/adr/001-single-universe.md` — ADR-001: one shared world on any number of
  nodes, one owner for each battle, player and zone.
- `docs/adr/002-dofus-baseline.md` — ADR-002: Dofus as mechanical baseline.
- `docs/adr/003-kameo-actors.md` — ADR-003: Kameo actors inside a node, gRPC
  between nodes.
- `docs/adr/004-postgres-sqlx.md` — ADR-004: persistence = Postgres via sqlx
  (implemented; optional at run time).
- `docs/adr/005-transport-crates.md` — ADR-005: transport crates (Tonic server,
  originally a Bevy app). Superseded by ADR-0008 for the app crate.
- `docs/adr/0006-auth-interceptor.md` — ADR-0006: OIDC bearer interceptor on
  every gRPC service.
- `docs/adr/0007-battle-service-rpcs.md` — ADR-0007: state-oriented RPCs, full
  snapshots instead of event deltas.
- `docs/adr/0008-gpui-client.md` — ADR-0008: gpui as the `hakurei-app` UI
  framework; battle view as gpui retained 2D.
- `docs/adr/0009-workspace-layering.md` — ADR-0009: content, client and agent
  crates (recorded retroactively).
- `docs/adr/0010-per-battle-actors.md` — ADR-0010: one world actor per battle
  (recorded retroactively).
- `docs/adr/0011-battle-ownership.md` — ADR-0011: which server owns a battle,
  and how it moves.
- `docs/adr/0012-declared-spellcards.md` — ADR-0012: declared spellcards, graze
  and cooldowns
- `docs/adr/0013-pure-battle-core.md` — ADR-0013: the battle simulation stays a
  pure function, without Bevy or an ECS
- `docs/adr/0014-events-between-players.md` — ADR-0014: how chat reaches players
  on other servers
- `docs/adr/0015-game-server-sdk.md` — ADR-0015: what is in the game server SDK
  (`hakurei-gameserver`) and what stays in `hakurei-server`
- `docs/adr/0016-feature-flags.md` — ADR-0016: OpenFeature flags that switch
  features off while the game runs
- `docs/adr/0018-downloads.md` — ADR-0018: the launcher, the download server,
  and art and fonts as files beside the program
- `docs/moderation.md` — what blocking a player does, and how to read reports

Kameo, Tonic and sqlx are all in use. The early rule that kept them out until
the simulation was proven no longer applies.
