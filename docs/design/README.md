# Hakurei Design Documents

Design suite for project-hakurei, derived from spec issue #1 and build-out
issues #2–#5. Companion to `docs/adr/` and `docs/agents/`.

- [architecture.md](architecture.md): The system as built: crates, server,
  client, main flows, state, configuration, ADR comparison and known gaps.
- [gdd.md](gdd.md): Game design: vision, the Touhou universe, duels, characters,
  progression, campaign, economy, fan-work rules and order of work.
- [data-model.md](data-model.md): Types as built: simulation, wire and database,
  and what each form leaves out.
- [characters.md](characters.md): Touhou character + faction data (reskin
  bible).
- [content-packs.md](../content-packs.md): How to add characters, duels, places and
  chapters without a change of the program.
- [story.md](story.md): the story of the game, its chapters, and how a step
  works.
- [lore.md](lore.md): Touhou lore: regions, characters, factions, spellcard
  canon, mapping to game.
- [art-direction.md](art-direction.md): How the game looks and feels: colours,
  type, figures, the land and danmaku.
- [accessibility.md](accessibility.md): What the European rules ask of the game,
  what it does, and what is still missing.
- [roadmap.md](roadmap.md): Milestone map of issues #1–#5, greyboxing gates, KPI
  targets per phase.
- [kpi.md](kpi.md): Success-metric catalog: definition, target, how measured.
- [qa.md](qa.md): Test/invariant plan, per-issue acceptance.
- [observability.md](observability.md): OTel/telemetry wiring, signals, and how
  to point the server at a collector.

`architecture.md`, `data-model.md` and `docs/agents/netcode.md` describe the
code. The other documents describe intent, and parts of them are older than the
code.

## Source of truth

- **North-Star (ratified): `docs/design/NORTH-STAR.md`** — the canonical pointer
  blessing the spec + ADRs as authoritative; every PR/review must stay
  consistent with it.
- Spec issues: `gh issue` #1 in `shikanime-studio/hakurei`.
- Architecture decisions: `docs/adr/000`–`0010`.
- Domain glossary + greyboxing phase: `docs/agents/domain.md`.
- Netcode contract: `docs/agents/netcode.md`.
- Touhou canon: Wikipedia "Touhou Project" (reachable from sandbox); Touhou Wiki
  was unreachable from the build environment (DNS blocked) — see `lore.md`
  notes.
