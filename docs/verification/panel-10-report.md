# Cycle-10 Adversarial Panel Report

Build: main @ 9484fe0 (2026-09-03). Dossier: C:/tmp/pt/dossier_10.md. Gate on
this build: 48/48 decisive, 0 draws, win rates in bounds, band adj/mid/far =
17/48/36 (L1), 10/52/38 (L3), 10/59/31 (L7).

## Scores

| Lens                      | Score | Headline                                                                                        |
| ------------------------- | ----- | ----------------------------------------------------------------------------------------------- |
| Casual/MMO progression    | 7/10  | Economy math genuinely casual-friendly; retention contract broken (#216); defeats teach nothing |
| Touhou tactics purist     | 5/10  | #278 verified as a NO-OP; archetype convergence makes the tactic layer decorative               |
| Domain-lore/genre-veteran | 7/10  | Faction balance structurally sound; draw-vs-loss gap narrows to 1 XP at repeat 4                |

Mean: 6.3 (Cycle-9 mean 7.7 — the drop is driven by the purist's source-level
audit, which is exactly what adversarial panels are for).

## Findings (consolidated, severity order)

### 1. #278 double-hold is a no-op; archetype rows converged (purist) — TOP PRIORITY

`population_playtest.rs:159-165`: both the "double-hold" branch and the normal
hold branch return `Command::EndTurn` with no state tracking. The PR body's
claimed mechanism does not exist in code; Turtle L3 went 67% → 75% on combined
main purely through #276's RNG re-shift. Compounding: Rusher and Turtle produce
IDENTICAL rows in all 12 paired matches — archetype decisions are not causal,
which undermines the archetype gate as a balance signal. FILED as #281 (p1/S).

### 2. One-stance meta after #276 (purist)

Mid-band (2-3) is hard-coded as the only rewarded stance (+20 vs -50/-100
elsewhere). Readable but shallow; boss-initiated band moves 9-14% of
transitions, far-band 39-43% at L7 vs ≤25% target. Follow-up after #281
re-measures (needs its own issue then).

### 3. No defeat postmortem (casual)

Battle-end HUD shows only "{faction} wins!" (hud.rs:654). Casual players lose
110-176-tick matches dealing 1 damage with zero teaching; the causes telemetry
(app/stance/player/idle) already exists server-side. The 60-XP "learning rep"
economy pays out without the learning. FILED as #282 (p2/M).

### 4. Retention contract broken (casual)

## 216 persistence: every XP number lives in an in-memory store; the HUD's own

end-of-battle line says "restart the server to play again."

### 5. Phase escalation numeric, not patterned (purist)

Phase urgency = flat ×(1+0.5·fired); L3=L7 win rate (68.8% both) — the L7 phase
buys 0.0pp. Escalation without outcome change.

#### 6. Draw-vs-loss gap at deep repeats (veteran)

Draw pays 29 vs loss 30 at repeat 4 (97%) — technically correct (draw never
out-pays loss) but the margin is 1 XP; a repeated-draw farmer nets ~nothing,
which is fine, but monitor if draw farming ever becomes optimal vs losing. No
defect; keep the MIN_WIN_PREMIUM sweep watching this.

#### 7. Threshold doc mismatch (casual)

Code `threshold(3) = 600` cumulative vs docs/dossier "L3 = 300". Reconcile so
tuning debates don't argue past each other. (S, documentation)

### Re-ranked backlog (post-panel)

1. #281 archetype/no-op fix (p1/S) — restores gate signal integrity
2. #216 persistence loop (p1/L, retention)
3. #211 TLS transport (p2/L, security) — in flight this cycle
4. #282 defeat postmortem (p2/M, retention)
5. Threshold doc reconciliation (p3/S)
6. Boss re-lunge / stance diversity (after #281 re-measures)
7. #275/#274 ADRs (p2/p3)
