## Research finding (refine)

Investigated the multiplayer surface at HEAD `f854a44` to map (a) current
multi-client battle support, (b) the lobby/party entry point, and (c) the
seed-by-party touchpoint. **Conclusion: the engine already supports >1 human
client in a single battle; what is missing is the _grouping_ layer (matchmaking,
party objects, per-battle instances) — not per-client sim support.**

### 1. Current multi-client battle support

- The gRPC `WorldActor` already supports more than one human client. Proof:
  `hakurei-server/tests/two_client_battle.rs` (#72) boots two distinct
  `BattleClient`s (`player-a`, `player-b`) over the real transport against a
  single authoritative `WorldActor`; each claims its own player entity via
  `SelectCharacter` (the #104/#156 join flow) and both drive that `WorldActor`
  to a resolved winner, with no regression to the single-player/AI paths.
- The join flow (#156, MERGED — _"second-client join flow — taken roster +
  double-claim reject"_) lives in `hakurei-server/src/lobby.rs`
  (`LobbyServiceImpl`): `GetSession` (verified subject), `ListCharacters`
  (server-driven roster with `taken` flags), `SelectCharacter` (binds
  subject→entity via `SetOwner`; rejects double-claim by a foreign subject).
  This is the identity-aware session + roster RPC (issue #20).
- The ownership model (`hakurei-core/src/world/ownership.rs`) maps each entity
  to `Owner::Subject(subject)` or `Owner::Ai`. `WorldActor::spawn(world)` then
  lets N distinct subjects each own one entity — so **>1 human works today; the
  cap is the number of player-faction spawns in the seeded scenario, not an
  actor limitation.** The skirmish/misty_lake scenarios seed exactly 2 player
  entities (Hakurei Reimu + Forest Marisa) → effectively 2 humans/battle today.
- A2A seam (#157, MERGED — _"stdin/stdout JSON-RPC gateway for external
  processes"_): `hakurei-agent/src/gateway.rs` is a line-delimited JSON-RPC
  bridge that is "just another client of `BattleClient`". It lets an external
  process attach and play, but it is agent-to-agent, **not** human matchmaking.

### 2. Lobby / party entry point

- **Today the lobby IS the identity-aware session + roster** in
  `hakurei-server/src/lobby.rs` (`LobbyService`). It is the natural extension
  point for party formation: `SelectCharacter` currently binds one subject→one
  entity per call; a party would group multiple subjects and bind them into the
  same battle/World.
- **There is no matchmaking, no queue, no party-group object, and no open-games
  list anywhere in the codebase.** A repo-wide grep for
  `party|matchmaking|matchmake|match_id|queue` returns only (a) the
  combat-encounter "party" in `hakurei-content/src/templates.rs` (`Side::Party`
  — the PvM player coalition vs Foes, _not_ human grouping) and (b) unrelated
  frame `queue` sources. The human "party" primitive does not exist; only
  per-entity owner binding does.
- **Only one game world exists.** `bootstrap::serve()` calls
  `WorldServiceImpl::new()`, which spawns a single authoritative `WorldActor`.
  Per-battle instances exist as a module
  (`hakurei-server/src/battle_registry.rs`, #84) but are **not wired into
  `serve()`**. So today there is exactly one shared battle; parties/matchmaking
  would need per-battle actor spawns (the #84 seam) keyed to a party/match id,
  plus a registry of open lobbies.

### 3. Seed-by-party touchpoint

- Encounter selection: `HAKUREI_SCENARIO` env (consumed in
  `hakurei-server/src/world_impl.rs::seed_world()`; falls back to `skirmish`).
  `Scenario::build()` (`hakurei-core/src/world/scenario.rs`) produces a `World`
  (map size + entity spawns: faction/class/pos/hp). `Reset` re-seeds the same
  scenario.
- **Seed-side primitive for parties already exists:**
  `hakurei-content/src/templates.rs::build_encounter(EncounterSpec { party: &[ClassId], mobs, boss })`
  composes party-vs-foes encounters and assigns entity ids `party 0..n` then
  mobs. The seed-by-party touchpoint = choose/build a `Scenario` for the party
  composition, spawn that `World` into a _per-battle_ actor (via
  `BattleRegistry`), and have party members `SelectCharacter` into its
  player-faction entities (Hakurei/Forest coalitions).
- **Turn-order gap (acceptance: "turn order respects party"):** turn order in
  the `World` sim is a round-robin over entity ids (`active_entity` cycles
  across all 0..n entities) — there is no group/initiative concept, and `Apply`
  authorization (`world_impl.rs::owns(entity, subject)`) is purely per-entity
  with no notion that two subjects share a party. Cooperative party turns /
  shared initiative would build on **#177** (contested initiative turn order,
  replay-safe seed).

### References / related cluster

- Multi-client join + A2A gateway: #156, #157, #104, #101, #20, #15.
- Per-battle instances (the wiring seam for many lobbies): #84.
- Turn order / party initiative: #177.
- Adjacent MP features: #180 (PvP modes: 1v1, 3v3 Koliseum, guild wars), #181
  (replay + spectator), #78 (open-world overworld/hubs).
- Key files:
  `hakurei-server/src/{lobby,bootstrap,world_impl,battle_registry}.rs`,
  `hakurei-agent/src/gateway.rs`,
  `hakurei-core/src/world/{scenario,ownership,actor}.rs`,
  `hakurei-content/src/templates.rs`.
