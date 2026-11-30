# Domain

Single-context repository. No monorepo workspace.

## Stack

- **Language:** Rust (edition 2024), `project-hakurei` crate.
- **Client UI:** gpui 0.2 in `hakurei-app` (ADR-0008; Bevy fully removed).
- **Developer environment:** Nix flakes + devenv (bootstrapped from
  `shikanime-studio/devlib`, `default` template).
- **Build/format:** `nix fmt`, `nix flake check --no-pure-eval` (local verify).

## Architecture notes

- Minimal at bootstrap: `Cargo.toml` declares the package with no dependencies
  yet. Treat this as greenfield.

## Glossary

- **Gensokyo** — the shared game world (the "single universe").
- **Spellcard** — an equippable ability; the Dofus-equivalent of a "spell".
- **AP / MP** — Action Points / Movement Points spent per combat turn.
- **Tactical grid** — the isometric combat board a battle is fought on.
- **Character** — a Touhou figure (Reimu, Marisa, …) acting as a Dofus-style
  class with its own spell set.
- **PvM / PvP** — youkai-boss dungeons vs. faction-vs-faction combat.

## ADRs

Architecture decisions are recorded as individual files under `doc/adr/`:

- `doc/adr/000-bootstrapping.md` — ADR-000: bootstrapped from devlib `default`,
  GitHub Issues tracker, Rust edition 2024.
- `doc/adr/001-single-universe.md` — ADR-001: single authoritative world sim, no
  sharding.
- `doc/adr/002-dofus-baseline.md` — ADR-002: Dofus as mechanical baseline.
- `doc/adr/003-kameo-actors.md` — ADR-003: authoritative server = Kameo actor
  cluster.
- `doc/adr/004-postgres-sqlx.md` — ADR-004: persistence = Postgres via sqlx
  (deferred).
- `doc/adr/005-transport-crates.md` — ADR-005: transport crates (Tonic server,
  originally a Bevy app). Superseded by ADR-0008 for the app crate.
- `doc/adr/0008-gpui-client.md` — ADR-0008: gpui as the `hakurei-app` UI
  framework; battle view as gpui retained 2D.

Current phase: Greyboxing — validating mechanics, not shipping. sqlx/Kameo stay
out until the sim seam (ADR-002 invariant) is proven in-process.
