# Cycle-13 Panel Report

Date: 2026-09-04 · Repo: shikanime-studio/hakurei · main @ post-#313 Panel: 3
lens-matched critics (source-verifying; purist + veteran re-dispatched timeboxed
after a first-batch timeout)

## Scope under review

First panel since the content buildout opened. Everything landed since Cycle-12:

| PR   | Slice                                                  | Lens most concerned |
| ---- | ------------------------------------------------------ | ------------------- |
| #307 | Curve source-of-truth (#184 s1)                        | Casual              |
| #308 | Milestone budgets L7/L9 (#184 s2)                      | Casual              |
| #309 | Push/pull displacement + Fantasy Seal — Push (#172 s1) | Purist              |
| #310 | Glyphs + Scarlet Mist (#172 s2)                        | Purist              |
| #311 | Account identity model (#178 s1)                       | Veteran             |
| #312 | Spell-point build overlay (#183 s1)                    | Casual/Veteran      |
| #313 | Economy: inventory/recipes/market stub (#185 s1)       | Veteran             |

## Gate telemetry (fresh run, post-#313)

GATE PASS — 48/48 decisive, 0 draws, archetype divergence 12/12.

| Tier | Win% | ticks | idleAP/100t | phase_reach | band adj/mid/far | dmg_taken |
| ---- | ---- | ----- | ----------- | ----------- | ---------------- | --------- |
| L1   | 75.0 | 67.0  | 67.3        | 2           | 15/47/38 (n=396) | 105       |
| L3   | 68.8 | 79.1  | 58.0        | 3           | 9/50/41 (n=449)  | 144       |
| L7   | 68.8 | 95.2  | 60.1        | 4           | 9/56/35 (n=548)  | 174       |

Curve monotone non-increasing (75.0 → 68.8 → 68.8), in bounds. Unchanged from
the pre-buildout numbers by design: #311-#313 are sim-invisible slices.

## Critic reviews

### Casual/MMO progression lens — C12: 9 → **C13: 9**

Verified milestones, spell points, accounts, and economy in source. The verdict:
backend depth grew but **the playable surface did not**. The casual session goal
chain is byte-identical to Cycle-12 — "stagnation dressed as progress," though
nothing regressed, hence 9 held. Specifics:

- Spell points are "a build the server imagines but the player cannot author"
  (no HUD editor; cap-5 across 3-4 cards is a one-session sink with no respec).
- The economy's Charm recipe is "a reward for a quest no player can start":
  nothing grants ore/fiber, no craft RPC exists. Market matching deferred behind
  #182 is fine; the sequencing (stub before acquisition) is the defect.
- **EPIC-GATE: #185 s2 craft RPCs + material drops** — converts the existing
  battle grind into a material goal ending in a stat that matters (+1 AP).

### Touhou tactics purist lens — C12: 7.5 → **C13: 8**

Both #172 picks verified in code, exactly as specified:

- Displacement queue applies after the victim loop with per-step
  bounds/occupancy re-checks; pull breaks before entering the caster's cell;
  each step emits `Event::Moved`.
- Glyph placement precedes the victim loop; turn-start glyph damage resets the
  escalation clock **only when it deals damage** — stall-abuse safe.
- AP coherence holds: Reimu's 3 AP push is a real trade-off inside a 7 AP
  budget; Remilia pairs Scarlet Mist (2 AP) with Fate Steal (3 AP) in one 8 AP
  turn.
- Mid-band is contested ground: L7 mid 56% (target >35%, C10 baseline 48%).
  Positional play is load-bearing (ai_move% 16.9-22.6), not decoration.
- Residual deductions: third-cycle L3=L7 flatness (option density without a
  win-rate gradient — #312 should create that gradient once visible) and ~60
  idle AP/100t (the AI economy hasn't caught up to the wider kits).
- **EPIC-GATE: #183 s2 equipment slot + build editor** — converts server-side
  build depth into actual tactical choices; the +1 AP Charm is already in the
  registry waiting for the slot.

### Domain-lore / genre-veteran lens — C12: 7 → **C13: 7**

The audit found real defects behind the green tests:

- **Craft is NOT dupe-proof under concurrency** (TOCTOU): check-then-consume has
  no DB transaction; `consume_exact` silently no-ops on failure; the output
  `add()` still runs — concurrent oversubscription produces items from nothing.
  Also dual-ledger divergence (Postgres + memory written unconditionally). The
  serial unit test proves only serial correctness.
- **Spell-point math is inverted**: Glyph +20%/pt on a multi-tick zone vs Damage
  +12%/pt single-hit with the same AP tax makes Glyph the dominant max-out;
  Freeze is a **taxed no-op** (gets nothing, still pays the 4+ pt +1 AP tax) — a
  footgun for the future build editor; small-base cards gain 0 from the first
  point (integer truncation).
- Market-matching-behind-#182 is defensible; the critique lands on
  **sequencing** (three tables shipped ahead of any acquisition path), matching
  the casual lens.
- FK chain sound; Fantasy Seal — Push canon-defensible; Scarlet Mist is the
  looser mapping (world-fog event as a 3-dmg glyph) — half a point of flavor
  nit.
- **EPIC-GATE: #185 s2 craft RPCs + drops** — craft is server-authoritative and
  self-affecting (no anti-cheat prerequisite); #182 gates the matching engine
  specifically, not the whole economy.

## Synthesis — cross-critic agreement

| Finding                                                        | Casual             | Purist             | Veteran            | → Action                |
| -------------------------------------------------------------- | ------------------ | ------------------ | ------------------ | ----------------------- |
| Economy has no acquisition path / no craft RPC                 | ✔ (EPIC-GATE pick) | —                  | ✔ (EPIC-GATE pick) | **#314** (p1)           |
| Spell points have no player-facing surface (build editor)      | ✔                  | ✔ (EPIC-GATE pick) | implied            | **#317** (p1)           |
| Craft TOCTOU / silent no-op consume                            | —                  | —                  | ✔ (code-traced)    | **#315** (p1, effort:s) |
| Spell-point math inverted (Glyph dominant, Freeze taxed no-op) | —                  | —                  | ✔ (math audit)     | **#316** (p2)           |

Trajectory: 7.7 → 6.3 → 7.3 → 7.83 → **8.0** (mean). Highest yet; held back from
a bigger move by the shared diagnosis: the last three slices built depth the
player cannot reach.

## EPIC-GATE verdict

**2/3 majority: #185 s2 craft RPCs + material drops opens next** (casual +
veteran), with the purist's #183 s2 build editor second. The implementation
order this sets:

1. **#315** craft transaction fix (effort:s — correctness before surface)
2. **#314** material drops + craft/inventory RPCs (makes #313 playable)
3. **#317** build editor (purist pick; needs #316's math fix first)
4. **#316** spell-point rebalance before the editor lets players discover the
   trap
5. #178 s2 profiles; #182 anti-cheat before market matching ever ships

Standing process note: CI dead since 08-26 (repo billing, user-owned); all
verification remains local gates, which are holding.
