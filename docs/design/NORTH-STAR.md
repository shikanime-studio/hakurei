# North-Star (ratified)

> Ratified at the v1 / alpha-class milestone (2026-08-22). Amended 2026-12-27
> for ADR-001 and ADR-003. This document is the canonical "North-Star" pointer
> for project-hakurei. It does not replace the spec; it _blesses_ the spec +
> ADRs below as the authoritative source of truth that every PR and review must
> stay consistent with.

## What is the North-Star

The product defined by **spec issue #1** — a single-universe Touhou MMO with
Dofus-like tactical combat — and the architecture decisions that make it real:

- **ADR-001** one shared Gensokyo: one overworld and one set of accounts, run by
  any number of nodes, with exactly one owner for each battle, player and zone.
  Clients are thin viewers issuing commands.
- **ADR-002** Dofus combat baseline (isometric tactical grid, AP/MP economy,
  spellcard range/AoE; Touhou is the reskin layer).
- **ADR-003** Kameo actors own the state inside a node, and nodes talk over
  gRPC.
- **ADR-004** checkpoint/persistence (progression deferred but the seam exists).
- **ADR-005** transport crates (gRPC surface over the authoritative sim).
- **ADR-0006** OIDC interceptor gating `Apply`/`Watch`/`Reset`.

## Canonical documents (the spec set)

- `docs/design/gdd.md` — gameplay design (core loop, combat, AP/MP, factions).
- `docs/design/architecture.md` — technical architecture, the `step` seam,
  client/server, ADR cross-refs.
- `docs/design/data-model.md` —
  `World`/`Command`/`Event`/`Character`/`Spellcard`.
- `docs/design/roadmap.md` — milestone map with verification gates + KPI
  targets.
- `docs/design/kpi.md`, `docs/design/qa.md` — success metrics + invariant plan.
- `docs/adr/000`–`005` — the binding architecture decisions.

## Ratification statement

The v1 work resolved the human-gated design issues (#9, #15, #16, #17, #18,
\#19, #20) and the agent-delegatable battle-loop bugs (#11, #12, #13, #14). With
those landed, the codebase implements the North-Star core loop:

1. Log into one shared Gensokyo (SSO; dev-mode guest for offline demo).
2. Select a Touhou character (LobbyService `SelectCharacter` binds the session
   subject to an entity via the ownership registry).
3. Turn-based tactical combat on an isometric grid with an AP/MP economy
   (authoritative `step` seam, server-side AI for non-owned entities).
4. One authoritative sim; clients replay `Watch` snapshots + tick-stamped events
   with gap detection and resync.

Out of scope for v1 (explicitly deferred in the spec, not regressions):

- Progression persistence across sessions (ADR-004 seam present, storage
  deferred).
- PvM dungeons vs. youkai bosses (lore exists; no dungeon zones yet).
- Production art/asset pipeline for the Touhou reskin.

Any PR that contradicts an ADR or a North-Star user story is a spec change and
must update this document (or the referenced ADR) before merge.
