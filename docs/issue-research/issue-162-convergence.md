## Critic-panel convergence (multi-perspective playtest, 2026-08-25)

Panel average **2.67/10** (bar 8.0). Three perspectives: Touhou Lore (3/10),
Dofus Tactician (2/10), Playtester Advocate (3/10).

### Cross-agreed root causes (≥2 critics each)

1. **Missing faction-relation resolver** — Hakurei declares no relations, so
   allies are enemies by omission. Reimu opens artillery on Marisa at t1, kills
   her t53; Mountain won 100% of skirmishes. (All 3 critics.)
2. **Perfect Freeze hits caster + ally** — enables the 42% frozen-air chain-lock
   (t21→t27→t41→t47). (All 3.)
3. **Freeze = ap=0/mp=0 dead slot, not clean skip** — double-denial that makes
   the lock airtight. (Lore #4, Tac #3, Play #2.)
4. **Remilia SDM = 58% coin-flip** — stat-check, no spellcard expression. (Lore
   #3, Tac #6.)
5. **Idle 14–18% across gate** — structural pacing dead zones. (Tac #8, Play
   #5.)

### Top-leverage fix (unanimous)

Two systemic changes, not numerical rebalances:

- (a) Relation-aware targeting: same-faction + scenario allies are non-hostile;
  excludes self/ally from AoE hit-set.
- (b) Freeze = clean skip + just-thawed immunity (per-target 1-turn), killing
  the chain-lock.

### Deliberately NOT filed

"L1 87.5% = too easy / no stakes" (Tac #7, Play #6) collides with the gate's
required progression design (high L1 is intentional for the L1→L7 curve).
Flagged for human judgment.

Tracked as issues #162 (this), #163 (freeze self/ally), #164 (freeze dead-slot),

# 165 (Remilia), #166 (idle ticks)
