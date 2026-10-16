## Goal

Implement the real progression loop: battles grant XP → levels unlock/upgrade
spellcards → progress persists across sessions.

## Why

- GDD §2 core loop ends in "gain progression → persist" — currently neither half
  exists: wins grant nothing, and ADR-004 persistence is an untested seam.
- #73 lands the CI-proven checkpoint round-trip; this issue is the gameplay
  consumer of that foundation.
- Canon justification: Touhou duels are non-lethal formal contests (lore §5) —
  repeated challenge, growth, and rematch are the fiction, not corpse-looting.

## Proposed shape

1. Model: account-level character sheet (level, XP, unlocked spellcards per
   class) owned by the session subject — separate from the in-battle entity.
2. Grant rules: resolved battles award XP (win/loss/participation weights);
   level thresholds unlock the next spellcard in the class kit or upgrade an
   existing card (+cost efficiency, not raw power creep — balance stays
   population-playtest-gated).
3. Persistence: character sheet rides the existing checkpoint path
   (`DATABASE_URL`); in-memory fallback keeps dev frictionless.
4. Battle integration: spawned entities derive stats/cards from the sheet; the
   deterministic sim itself does NOT change (progression is pre-battle
   configuration — ADR-001 invariant preserved).
5. Anti-farm guard: repeatable encounters give diminishing XP (keeps the
   escalation economy honest).

## Acceptance

Win battle → XP granted → level-up unlocks a card → disconnect → reconnect →
sheet intact. Sim determinism tests unaffected. Balance gate
(`population_playtest`) green with leveled kits.

## References

- `docs/design/gdd.md` §2 (core loop), §8 (progression deferral)
- ADR-004; depends on #73 (persistence proven) + content crate (kit data)
