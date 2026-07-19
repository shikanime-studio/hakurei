# Domain

Single-context repository. No monorepo workspace.

## Stack

- **Language:** Rust (edition 2024), `project-hakurei` crate.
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

- ADR-000: Bootstrapped from devlib `default` template; GitHub Issues is the
  tracker; Rust edition 2024.
- ADR-001: **Single-universe architecture.** One shared authoritative world
  simulation, no sharding or parallel worlds. The product *is* "single
  universe", so a single sim keeps state consistent and avoids cross-shard
  complexity.
  - Ceiling: one sim caps concurrency; upgrade path is zone-based sharding
    (`ponytail:` decide later only if load demands).
- ADR-002: **Dofus as the mechanical baseline.** Turn-based tactical combat on
  an isometric grid with an AP/MP economy; Touhou reskins classes, spells, and
  factions. No new combat model invented.
- ADR-003: **Authoritative server = Kameo distributed actor cluster.** One
  authoritative sim (ADR-001) implemented as Kameo actors; the cluster provides
  distribution/fault tolerance. Clients remain thin command issuers.
- ADR-004: **Persistence = Postgres via sqlx.** Kameo actor state is hot data
  in memory; Postgres is the checkpoint store. Checkpoint cadence TBD.
- **Phase:** Greyboxing. Out of MVP/PoC scope — validating mechanics, not
  shipping. Don't pull sqlx/Kameo until the sim seam (ADR-002 invariant) is
  proven in-process.
- ADR-005: **Transport crates exist**, crossing the Greyboxing boundary by
  explicit human request. `hakurei-client` = Bevy (bin), `hakurei-server` =
  Tokio + Tonic. Both currently stubs; the gRPC proto is deferred until the
  sim Command/Event types (#2) are defined — transport speaks those types, not
  invented ones.
