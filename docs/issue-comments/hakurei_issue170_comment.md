## Research finding (refine)

### Current tier-escalation state — cited from `hakurei-core/tests/leveled_balance.rs` (HEAD `f854a44`)

Re-ran the shippable gate `leveled_population_balance_gate` (48 matches: 3 tiers
× 4 styles × 4 scenarios). Live numbers:

| tier | player win% | boss `phase_reach` | enemy bulk (mob / boss×factor) |
| ---- | ----------- | ------------------ | ------------------------------ |
| L1   | 87.5%       | 2                  | 100 / ×1.00                    |
| L3   | 81.2%       | 3                  | 130 / ×1.15                    |
| L7   | 75.0%       | 4                  | 170 / ×1.35                    |

### Is "L3==L7" still true? — Partially. The literal number is now false; the kit/AI flatline is still true

- **Win-rate**: L3 (81.2%) ≠ L7 (75.0%) — a real 6.2-pt decline, so the original
  "identical at 75%" claim is **outdated**. BUT the decline is **100%
  HP-bulk-driven**: `build_leveled` scales only `max_hp` per tier (mob 130→170,
  boss factor 1.15→1.35). Hold HP constant and the rates collapse back together.
  No new enemy mechanic is involved.
- **Kit/AI past L3**: For **3 of 4 scenarios** (skirmish, misty_lake,
  bamboo_forest) the enemy `spellcard_set` is **never re-kitted per tier** —
  only the player side is (via `tier_kit`). So for those, L3 and L7 differ
  _only_ in HP sponge. The literal L3==L7 kit/AI flatline **still holds** there.
- **SDM boss (#141)**: `attach_boss_phases(phase_count)` does escalate —
  `phase_reach` 2→3→4, enforced by GATE 4 (`assert!(p1 < p3 && p3 < p7)`). At L7
  Remilia gains a **4th phase** (`P3` "devil ender", 17+15 dmg, no lifesteal).
  This is the _only_ per-tier kit/AI escalation in the codebase. **However** it
  is (a) SDM-only, and (b) damage-up, not a new _mechanic_ — no debuff immunity,
  no forced reposition, no AoE beyond what `P1` already had, no phase-gated
  reactions. It's "more of the same bar," not the hard-counter mechanics the
  acceptance wants.

### CI clamp the issue cites — real but inactive here

`leveled_balance.rs` PROGRESSION CURVE: `assert!(l7 <= l1 + 5.0)` (≈line 620) —
the `L7<=L1+5%` clamp exists. But actual L7 (75.0%) is L1−12.5, far inside the
bound, so the clamp is a safety net, **not** what produces the 75%. (The gate
comment at lines 577–583 also admits player tier scaling "does not yet move
outcomes, because budgets are non-binding at these scenario sizes.")

### Exact escalation touchpoints (data-model)

- `hakurei-content/src/boss_attachments.rs` →
  `remilia_sdm_phases(max_hp, phase_count)` +
  `attach_boss_phases(&mut w, phase_count)`: the **only** tier-keyed kit
  escalation. `phase_count` L1=2 / L3=3 / L7=4; kits slice `P0..Pn` (P2 gated
  tier3+, P3 gated tier7).
- `hakurei-core/tests/leveled_balance.rs::build_leveled` →
  `mob_bulk`/`boss_factor` (100/130/170, 100/115/135). Enemy `spellcard_set` is
  **not** re-kitted; only `max_hp` changes.
- `leveled_balance.rs` GATE 4 (≈lines 683–708): strictly-increasing
  `phase_reach`.
- `leveled_balance.rs` PROGRESSION CURVE (≈lines 619–624): `l7 <= l1 + 5.0`
  clamp.

### Verdict for #170

- Acceptance "escalate enemy KIT+AI per tier (debuff immunity / AoE / forced
  reposition / phase-gated reactions)" → **NOT MET**. Only the SDM boss gains
  extra _damage_ phases; no new mechanic type anywhere; mobs get none.
- "L7 diverges from L3 via mechanics not HP bar" → **NOT MET** (the gap is
  bulk-only).
- "Gate asserts L7 enemy uses ≥1 mechanic absent at L3" → **PARTIAL**: GATE 4
  asserts a 4th phase (absent at L3) but that's a damage phase, not a distinct
  mechanic.
- The original dossier "Mountain 100% skirmish" claim is **not reproduced** by
  this gate (skirmish here is 100% _player_ win by the tutorial-parity band) —
  it comes from a different harness; this gate does not model faction dominance,
  so that acceptance item is still unverified here.

**Refine suggestion**: retire the literal "L3==L7 75%" framing (numbers moved)
but keep #170 open — the _mechanic_ escalation gap is real and unaddressed for
3/4 scenarios and for all mobs.
