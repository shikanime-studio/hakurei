# Hakurei Design Documents

Design suite for project-hakurei, derived from spec issue #1 and build-out
issues #2–#5. Companion to `docs/adr/` and `docs/agents/`.

- [architecture.md](architecture.md): Technical architecture: systems, the
  `step` seam, client/server, ADR cross-ref. Mermaid schema + sequence diagrams
  for the crates, runtimes, state machine, and key flows.
- [gdd.md](gdd.md): Gameplay design: core loop, combat model, AP/MP, spellcards,
  factions, progression.
- [data-model.md](data-model.md): Data shapes for
  `World`/`Command`/`Event`/Character/Spellcard (+ Mermaid ER schema).
- [characters.md](characters.md): Touhou character + faction data (reskin
  bible).
- [lore.md](lore.md): Touhou lore: regions, characters, factions, spellcard
  canon, mapping to game.
- [roadmap.md](roadmap.md): Milestone map of issues #1–#5, greyboxing gates, KPI
  targets per phase.
- [kpi.md](kpi.md): Success-metric catalog: definition, target, how measured.
- [qa.md](qa.md): Test/invariant plan, per-issue acceptance.
- [observability.md](observability.md): OTel/telemetry wiring, signals, and how
  to point the server at a collector.

Scope: design-only. No networking/rendering libs until the sim seam (#2) is
proven (see ADR-002, `docs/agents/domain.md` greyboxing note).

## Source of truth

- **North-Star (ratified): `docs/design/NORTH-STAR.md`** — the canonical pointer
  blessing the spec + ADRs as authoritative; every PR/review must stay
  consistent with it.
- Spec issues: `gh issue` #1 in `shikanime-studio/hakurei`.
- Architecture decisions: `docs/adr/000`–`0007`.
- Domain glossary + greyboxing phase: `docs/agents/domain.md`.
- Netcode contract: `docs/agents/netcode.md`.
- Touhou canon: Wikipedia "Touhou Project" (reachable from sandbox); Touhou Wiki
  was unreachable from the build environment (DNS blocked) — see `lore.md`
  notes.
