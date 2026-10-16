# hakurei Playtest Dossier — Iteration 4 FINAL (tier progression shipped)

Generated: 2026-08-25. Validation: in-process population gate (#92), 4
archetypes × 3 tiers × 4 scenarios = 36 matches.

## What changed this iteration

Three harness bugs fixed (PRs #136/#137/#138): gate now attaches boss phases,
re-kits both player factions, and counts SDM as enemy. One design fix shipped
(PR #139): **enemy bulk scales with player tier** — L1=100, L3=130, L7=170 HP.

## Corrected live telemetry (post #139)

| Tier | Win% | Avg ticks | Leads | Margin | Idle  | phase_reach |
| ---- | ---- | --------- | ----- | ------ | ----- | ----------- |
| L1   | 87.5 | 72.8      | 2.4   | 32.7%  | 15.6% | 2           |
| L3   | 75.0 | 90.7      | 4.1   | 36.2%  | 18.6% | 2           |
| L7   | 75.0 | 91.4      | 3.0   | 48.1%  | 14.3% | 2           |

- **Progression curve now real**: L1 87.5% → L7 75.0% (higher tiers harder;
  CI-enforced `L7 <= L1 + 5%`).
- **Boss escalation witnessed** in population: `phase_reach 2` every tier
  (Remilia crosses both 110/55 HP thresholds — #127 ceremony fires).
- **Per-scenario**: skirmish 100, misty_lake 83.3, scarlet_devil_mansion 58.3,
  bamboo_forest 75 (3/12 lose).
- All 36 matches resolve; two passive-brain cells (125–138t) end via
  sudden-death (#65), not stalls.
- SDM is a real 4th faction (enemy), with a genuine 58% coin-flip boss duel.

## Open (honest carry-forward)

- L3 and L7 are identical (75%) — bulk scaling saturates; deeper tier
  differentiation (enemy kit/AI) is future work, not blocking.
- 2 intro cells run 125–138t with the passive brain; they resolve but feel slow.
  Live-brain pacing unverified (#110).
