## Research finding — Cluster A is already shipped (PR #67 / issue #63)

The three clustered issues (#162 relations, #163 freeze-excludes-ally, #164
freeze-dead-slot) describe a build state that **no longer exists**. Resolved via
research into current source + regression tests on HEAD (f854a44).

### Evidence (current source)

- **#163 (freeze excludes caster/allies):**
  `hakurei-core/src/world/sim.rs:354-365` — "Freeze and Drain never hit the
  caster or the caster's faction allies (issue #63)". Confirmed by test
  `freeze_excludes_caster_and_ally`.
- **#164 (just-thawed immunity, no chain-lock):** `sim.rs:189-201` — frozen
  entity clears status + `freeze_immune = true` for one turn, "breaks the
  alternating chain-lock (issue #63)". Confirmed by
  `freeze_immune_prevents_immediate_rechain` +
  `frozen_turn_fast_forwards_without_zero_slot`.
- **#162 (relations resolver + Hakurei↔Forest ally):**
  `hakurei-core/src/world/character.rs:66,72` declares
  `FACTION_HAKUREI ↔ FACTION_FOREST` Ally; `is_hostile()` is the authority;
  `ai.rs:26` filters enemies via `is_hostile()`. Skirmish spawns **Marisa as
  `FACTION_FOREST`** (`scenario.rs:43`), not Hakurei. Confirmed by
  `hakurei_and_forest_are_not_hostile` +
  `reimu_does_not_damage_marisa_while_mountain_lives`.

### Why the panel missed this

The cited beat sheet (`C:/Users/shika/beat-sheet.txt`, 2026-08-24 08:46) and
dossier predate PR #67 (merged 2026-08-24). The 42% frozen-air /
Reimu-kills-Marisa capture is from a pre-#63 build. Git confirms
`freeze immunity/ally-exclusion, faction alliances` landed in commit `8babcd6`
(#67).

### Verification run (2026-08-25, HEAD f854a44, default msvc target)

- `cargo test -p hakurei-core --test freeze_chain_lock --test team_alliance --test battle --test characters`
  → all 29 pass.
- Full `hakurei-core` suite → **90 tests, 0 failed**.

### Disposition

Cluster A is **already resolved in source + covered by regression tests**. No PR
needed. Issues #162/#163/#164 closed as already-shipped-with-evidence. The
critic-panel backlog's remaining live work is #165 (boss coin-flip), #166 (idle
ticks), #168 (client visibility), #169 (agent brain), #170 (progression depth) —
and the beat sheet driving those must be regenerated against current HEAD before
any further PR.
