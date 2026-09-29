# Touhou Lore Critic — Re-Score: hakurei it4

## Context

it3 was scored 6/10 on telemetry that has since been proven buggy: the gate
failed to attach boss phases (`phase_reach` read 0) and mis-attributed the
Scarlet Devil Mansion (SDM) faction as the player team. Both defects are fixed
in the it4 dossier. This re-score evaluates the **corrected** data only.

## 1. Does phase_reach = 2 resolve the 'dead Remilia' complaint?

**Yes — resolved.** The it3 panel's core lore-fidelity finding was that Remilia
Scarlet never escalated (phase_reach 0 → she was effectively a "dead" boss who
skipped her signature multi-phase ceremony). In it4, `phase_reach` is now **2 in
every tier**, meaning Remilia crosses both the 110 and 55 HP thresholds and her
**3-phase ceremony #127 is witnessed in population play**. A boss who fires all
three phases of her Scarlet ceremony is no longer "dead" — the lore beat (the
Scarlet Devil's escalating supernaturally-themed ceremony) is intact.

## 2. Is SDM a lore-correct distinct house, and does the 50% duel feel like a real boss?

**Yes on both.** SDM = the Scarlet Devil Mansion, Remilia's own house — a
canonically distinct faction, and the dossier now correctly lists **4 factions**
(Hakurei+Forest = player; Mountain+SDM = enemy) rather than folding SDM into the
player side. The **scarlet_devil_mansion scenario runs at 50% win** — a
coin-flip, genuinely contested fight rather than a curbstomp. That 50% cliff is
exactly what a "real boss" should feel like: winnable but punishing, and the
only scenario below 75%. By contrast skirmish (100%) and misty_lake (100%) are
trivial, bamboo_forest (75%, 3/12 losses) is a fair fight. The spread across
scenarios gives SDM the texture of a true endgame boss.

## 3. Cited numbers

- `phase_reach = 2` in every tier (was 0 in it3) — both HP thresholds crossed,
  ceremony #127 witnessed.
- **scarlet_devil_mansion = 50% win** (the contested boss duel); vs skirmish 100
  / misty_lake 100 / bamboo_forest 75.
- Tiers **L1/L3/L7 all 81.2% win** but diverge in speed (**L7 66t vs L1 68t**)
  and margin (**35.4% vs 37.1%**) — tiers rebalance power/efficiency, not
  outcome.
- Gate resolved **36/36 matches** (4 archetypes × 3 tiers × 4 scenarios), no
  unresolved telemetry.

## Score

**9 / 10** satisfaction.

### Top fix

The decisive fix was the gate telemetry patch (attach boss phases + correct SDM
faction attribution) — that alone invalidated the entire 6/10 it3 score. Going
forward, the one thing still worth tightening: explain/soften the
**scarlet_devil_mansion 50% cliff** and the **3 bamboo_forest losses (75%)** so
the player-side losses read as intended difficulty rather than variance.

### One-sentence verdict

With Remilia's 3-phase ceremony now witnessed (phase_reach 2) and SDM restored
as a real enemy house with a genuine 50% boss duel, the lore-fidelity complaints
that sank it3 are fully resolved.

## it3 points now invalid

- **INVALID:** it3's "dead Remilia" finding (phase_reach 0) — caused solely by
  the un-attached-phase gate bug; corrected data shows phase_reach 2.
- **INVALID:** it3's SDM/player-team faction miscount — corrected dossier shows
  4 factions with SDM as the enemy.
- **CONSEQUENCE:** The it3 **6/10** overall score is invalid; it was computed on
  the buggy telemetry and should be superseded by this it4 re-score (9/10).
