## Research finding (refine)

### Current curve state (per `hakurei-core/tests/leveled_balance.rs` gate, HEAD f854a44)

The leveled gate (`leveled_population_balance_gate`) measures 4 styles × 3 tiers
(L1/L3/L7) × 4 scenarios = 48 matches, all decisive (0 tick-cap draws). The
numbers in #160 (L1 87.5% | L3 81.2% | L7 75.0%, bounds [20,90]) match the
gate's own printed telemetry, so the report is accurate.

What the gate _actually_ enforces:

- **GATE 2** per-tier bound is `(lo, hi) = (20.0, 90.0)` (line 592) — **not
  85%** as the stale comment at lines 577–583 claims. L1 at 87.5% is therefore
  comfortably inside the ceiling.
- **Progression-curve assertion** (lines 619–624): `assert!(l7 <= l1 + 5.0, …)`.
  This only blocks the curve going _up_ (L7 more than 5pp easier than L1). A
  **flat** curve (L7 == L1, e.g. 87.5% == 87.5%) **passes**. There is **no
  minimum downward slope**, so "too flat" is structurally invisible to CI today.
- **GATE 3** (lines 626–639) only requires Generalist to _win_ intro scenarios
  at L1 (except `bamboo_forest`). It sets no L1 ceiling and no L1 rate floor
  beyond the generic [20,90].

**Is 87.5% L1 an intended floor?** No. It is an emergent artifact of non-binding
tier budgets. The gate comment (lines 580–583) says it plainly: _"the shared
~83% baseline (all tiers) vs the scripted AI is itself a finding … Tier scaling
needs budget-tight scenarios or MP-gated cards to matter."_ L1 gets only 1
card + 0 AP discount (lines 38–47); because those budgets aren't binding at
these scenario sizes, outcomes don't move and the whole curve hovers ~83%. 87.5%
is just where L1 lands, not a design target.

### Overlap with #170

# 170 names the specific symptom **L3 == L7 == 75%** ("tier climb is HP-sponge

no kit/AI escalation past L3") and explicitly notes the `L7<=L1+5%` clamp
"clamps the win-rate number rather than adding depth." #160 is the broader
umbrella: the _whole_ curve is flat (87.5→75, only −12.5pp) **and L1 is too
easy**. They share the same root defect — tier scaling only moves enemy HP bulk
(L1=100 / L3=130 / L7=170, lines 107–111) + boss `phase_reach` (2/3/4, lines
133–137), never enemy kit/AI.

Distinction: #160 additionally wants **L1 lowered** (the 87.5% ceiling
complaint) which #170 does not touch; #170 additionally wants **multi-archetype
viability** (Mountain 100% skirmish) and a concrete new gate assertion — _"L7
enemy uses >=1 mechanic absent at L3."_ Recommend co-tracking: #170's
kit-escalation work supplies the "L7 bite" half of #160; #160 remains the
umbrella for curve shape + L1 ceiling.

## Concrete levers (none break the existing gate)

1. **Add a minimum-spread assertion** to close #160's blind spot: e.g.
   `assert!(l1 - l7 >= 10.0, …)` alongside the existing `l7 <= l1 + 5.0`. This
   makes "too flat" a CI failure. Bounds [20,90] already permit L7 as low as
   20%, so a steeper drop is safe.
2. **Lower the L1 ceiling** — either drop the generic `hi` from 90 to ~85
   (reconciling the stale comment) or add a per-tier L1 band, so L1 can't sit at
   87.5% effortlessly. Keep GATE 3 (Generalist L1 wins) intact — only tighten
   the ceiling, not the floor.
3. **Difficulty levers that create real spread** (per #74 / #160 direction 1):
   introduce a **budget-tight or MP-gated scenario** so the L1 kit (1 card, no
   discount) is actually constrained → L1 harder; and escalate **enemy KIT/AI
   per tier past L3** (debuff immunity, AoE, forced reposition) so L7 bites via
   _mechanics_, not HP bulk. This is exactly #170's acceptance and its proposed
   gate assertion.
4. **Doc fix**: the comment at lines 577–583 (claims 85% upper bound + "~83%
   baseline") is stale vs the actual `(20.0, 90.0)` code — correct it so future
   readers aren't misled.
