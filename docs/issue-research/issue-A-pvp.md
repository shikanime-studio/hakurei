## Goal

Connect a second human client to the _existing_ single `WorldActor` so two
players share one authoritative battle (faction PvP / co-op PvM). This is the
highest-leverage step toward the North-Star "single-universe MMO" claim.

## Why now

- `NORTH-STAR.md` user story 7 calls for faction-vs-faction PvP; currently only
  one player slot is human-filled — the second is AI-driven.
- `LobbyService::SelectCharacter` already binds a session subject to an entity
  via the ownership registry (`docs/design/architecture.md` §1, §4). The seam
  exists; the second client join path does not.
- Proves the MMO promise with **minimal new infra** (no sharding, no new actor).

## Proposed approach

1. Extend `LobbyService` to let a second client join an existing battle session
   and bind to the remaining player-team entity (Hakurei/Forest slots).
2. Both clients issue `Apply` through the same `WorldActor` seam the AI driver
   uses; no changes to `step`/`ai::decide`.
3. Client `net.rs` already reconnects via `Return to World`; reuse for the
   second seat.
4. Gate with an e2e: two `hakurei-app` (or playtest agents) in one battle,
   assert both issue legal commands and the match resolves.

## References

- `docs/design/NORTH-STAR.md` (user stories 1, 7, 9)
- `docs/design/roadmap.md` Phase 5 (scale/launch, future)
- `docs/design/architecture.md` §3 (runtime server model), §4 (client model)
- ADR-001 (single authoritative world sim), ADR-003 (Kameo actor)

## Acceptance

Two human clients complete a battle on one `World` actor; both player commands
are applied; winner resolves. No regression to single-player or AI-driven paths.
