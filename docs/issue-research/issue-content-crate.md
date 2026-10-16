## Goal

Extract all game content out of `hakurei-core` into a dedicated
`hakurei-content` crate, so the engine stays generic and content grows without
touching sim code.

## Why

- Characters (`character.rs`) and scenarios (`scenario.rs`) are hardcoded inside
  `hakurei-core/src/world/` — adding a class or encounter currently means a
  core-engine change (and a core re-release).
- The roadmap calls for roster/scenario expansion (#74) and a multi-chapter
  campaign; both need a content pipeline, not hardcoded tables.
- Clean layering: `hakurei-core` (engine: sim, grid, turn logic) ←
  `hakurei-content` (data: classes, spellcards, scenarios, encounters) ←
  server/app (composition).

## Scope

1. New workspace member `hakurei-content` depending only on `hakurei-core`.
2. Move class definitions, spellcard sets, budgets, faction/alliance tables, and
   the scenario registry into it behind stable traits/registries the core
   already consumes.
3. Server boot resolves content via the registry (`HAKUREI_SCENARIO` unchanged);
   `find_scenario` moves to content.
4. No behavior change: same stats, same seeds, same test outcomes.

## Acceptance

- Workspace builds; full suite green with identical convergence results.
- Adding a hypothetical new scenario requires zero edits under
  `hakurei-core/src/`.
- `population_playtest` runs unmodified against content-sourced data.

## References

- `docs/design/characters.md`, `docs/design/lore.md` (content source of truth)
- #74 (expansion depends on this pipeline)
