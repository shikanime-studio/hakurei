# Critic Review 2/3 — Genre-Veteran Tactician (AP/MP economy lens), Iteration 2

Scope: `hakurei-dossier-it2.md`, delta against my it1 review (5/10, top fix
"make AP bind again").

## Did the fix land? Yes — where budgets actually bind

This is a textbook verified fix. The predicted causal chain materialized
exactly: bind AP → extra cards change decisions instead of stacking damage → L7
inversion fixed (58%→83%), progression monotonic, ticks −10% across tiers. The
dossier even keeps my it1 language ("change nothing while budgets are
non-binding") and applies the correct remedy. Credit where due: this is what
accepting critic feedback looks like, telemetry A/B and all.

## But the binding audit shows it landed on half the matrix

Recomputed from static data (kit totals vs turn budget):

| Class   | 1 card    | L3 (2 cards)   | Full kit                    |
| ------- | --------- | -------------- | --------------------------- |
| Reimu   | 4/7 slack | 7/7 slack      | 10/7 **BINDS**              |
| Marisa  | 5/8 slack | 8/8 exact-dump | 11/8 **BINDS**              |
| Cirno   | 3/7 slack | 5/7 slack      | 5–10/7 binds only w/ Freeze |
| Remilia | 3/8 slack | 6/8 slack      | 8/8 exact-dump              |

- **L1 ≡ L3 bit-identical (83% / 65.1 / 14.7) is now arithmetically
  guaranteed**, not mysterious: every two-card kit fits inside its budget with
  1–3 AP slack, so the L3 grant is absorbed by slack and the scripts play
  identical games. My it1 acceptance criterion was "verify L3 > L1 empirically."
  It still reads L3 == L1. The dossier knows why ("non-binding _at that tier_")
  but hasn't fixed it.
- **Exact-dump is its own degeneracy**: Remilia 8/8 and Marisa-at-L3 8/8 can
  cast the whole bar with zero leftover — that removes the save-vs-spend tension
  rather than creating it. Binding should mean _forced choice_, i.e. kit total
  meaningfully above budget (Reimu 10/7 is the model; 8/8 is autopilot with
  extra steps).
- **Meiling still ships 11/5** while the pass tightens everyone else — one live
  exception to the rule the whole iteration was about, pending in "the same
  tuning pass" that already shipped. Ship the number or don't claim the
  invariant.

## "Monotonic" is doing heavy lifting

83 / 83 / 83 is flat, not ascending. The fix removed the inversion by flattening
everyone to the AI baseline, not by making higher tiers win more. Tier identity
now shows only in pace (63.3 vs 65.1 ticks, ~3%) — a differentiation signal of
nearly zero. Meanwhile all-tier 83% against the Mountain AI says the deciding
variable isn't tier power at all; it's the beatable scripted opponent (#110
passivity). Until the baseline pushes back, no amount of budget tuning can
produce tier-separated win rates — you're tuning the throttle of a car held by
handbrake.

## Untouched from it1

- Melee dmg/AP gradient intact (range-1 ~3.9 vs range-4+ ~2.7): rush/turtle
  poles and degenerate mid-band presumably persist; it2 dropped archetype-split
  data, so this is unverified either way — bring the archetype table back next
  pass.
- Perfect Freeze freeze-chain diminishing returns: absent. Ticks −10% relieves
  pacing pressure but the structural stall engine remains legal.
- Small plus: Remilia's 3-phase duel adds real tempo pressure in one scenario
  (phases punish passivity) — the right instinct; generalize it beyond SDM.

## What decides games — still unanswered

it1's scariest gap survives: HP pools (Remilia 220) vs post-cut burst (~24/turn)
still means attrition can't decide anything inside 65 ticks, so wins come from
AI self-destruction, not combat decisions. Faster games are not the same as
decisive games.

SCORE: 7/10

TOP FIX: Make budgets bind at _every_ tier — cut scenario budgets to ~5–6 AP at
L1/L3 (or reprice per-tier) until two-card kits force a real cast-vs-move
choice, targeting kit totals ~120–140% of budget (Reimu's 10/7 shape), kill the
8/8 exact-dumps, ship Meiling 11/5→8/4, then verify L3 ≠ L1 and a non-flat
win-rate curve — ideally against an AI baseline that isn't uniformly beatable.

VERDICT: The core resource finally works where budgets bind and the L7 collapse
is genuinely fixed, but binding stops exactly where progression needs it — L3
grants vanish into slack, every tier flatlines at 83% versus a passive AI, and
the melee efficiency gradient plus freeze-chain stall risk are untouched.
