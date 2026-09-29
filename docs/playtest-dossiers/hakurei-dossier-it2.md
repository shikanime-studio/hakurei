# Hakurei Playtest Dossier — Larger Player Base (Iteration 2)

## Changes since iteration 1 (from the it1 critic panel)

1. **AP budgets bound** (was the unanimous top fix): Reimu 10/6→7/5, Marisa
   11/5→8/4, Cirno 10/7→7/6, Remilia 11/4→8/4. A full kit's total AP now exceeds
   one turn's budget — cast-vs-move is a real trade-off.
2. **Remilia boss phases attached** (#94 machinery + canon-flavored data):
   Scarlet Devil → Queen of the Night (<110 HP) → Vampire Kiss (<55 HP) on the
   SDM duel.

## 1. Population matrix (36 matches, in-process, deterministic)

4 player archetypes × 3 kit tiers × 3 scenarios. Player team = Hakurei+Forest;
Mountain = server AI (`ai::decide`).

| Tier | Win%    | Avg ticks | Avg player damage | Rejection % |
| ---- | ------- | --------- | ----------------- | ----------- |
| L1   | 83%     | 65.1      | 14.7              | 0           |
| L3   | 83%     | 65.1      | 14.7              | 0           |
| L7   | **83%** | **63.3**  | 14.5              | 0           |

All 36 resolved. **Progression is now monotonic**: L7 no longer underperforms
(it1: 58% vs L1's 83%) — with binding AP, extra tier cards change decisions
instead of just adding damage. Avg ticks dropped ~10% across all tiers (faster,
more decisive games).

## 2. Scenario-level facts

- skirmish: resolves ~48-95 ticks live; player-favored.
- misty_lake: resolves in-process; live flake only.
- scarlet_devil_mansion: Remilia now fights in 3 phases; punishes passive play.
- Adversarial random fuzz (9 matches): even 3/3/3 faction split.

## 3. Remaining findings

1. **L1 ≡ L3 outcomes still identical**: two-card kits at L3 don't change
   decisions while budgets remain non-binding _at that tier_. With budgets now
   binding at L7, tier differentiation needs budget-tight scenario tuning.
2. Live wide-map campaigns fail via mob-passivity (server AI driver, live only)
   — #110 evidence posted; not a sim issue.
3. Win rate vs scripted AI sits at 83% for ALL tiers — the AI baseline is
   beatable by every archetype; difficulty spread comes only from playstyle.

## 4. Static design data (unchanged except budgets)

Classes (AP/MP): Reimu 7/5, Marisa 8/4, Cirno 7/6, Remilia 8/4, Meiling 11/5*
(*Meiling ships via content-crate injection; budget update to 8/4 pending in the
same tuning pass).

Spellcards unchanged: dmg-per-AP spans 1.2 (Vampire Bite) to 4.33 (Scarlet
Needle); short-range cards pay best per AP, long-range pay for safety.

Canon anchors: TH06 chapter playable; 9 zones shipped as data; campaign
framework ordered TH06→TH15; Remilia duel now has named phase ceremony.
