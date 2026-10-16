# Hakurei Tactical Battler — Playtester Satisfaction Review (Iteration 1)

**Reviewer role:** The Playtester Advocate (felt-experience only; no
source-material knowledge) **Basis:** `hakurei-dossier-it1.md` — 36-match
population matrix (4 archetypes × 3 kit tiers × 3 scenarios), deterministic,
in-process. No franchise knowledge assumed.

---

## 1. Tension Curve

- **There isn't one, because most cells cannot be lost.** L1 aggregate win rate
  is **83%**, and two archetypes sit at **100%** (Rusher, Generalist). A match
  whose outcome is decided before tick 0 has no curve — it's a conveyor belt.
  Drama requires the possibility of loss; this matrix contains almost none.
- **The one piece of threatening content is toothless.** The dossier admits boss
  phases (#94) shipped but are "**not yet attached to any scenario's boss**" —
  Remilia (220HP, drain kit) is still a static-kit punching bag. The only
  recorded moment where the server AI actually punished someone (Mountain
  winning the Turtle-vs-SDM cell) is cited from **prior runs**, not this matrix.
  My climax content is a placeholder.
- **Zero drama metrics are reported.** No lead changes, no comeback events, no
  margin-of-victory data across 36 matches. The dossier measures whether matches
  end; it never measures whether any of them were ever in doubt. From where I
  sit, "resolved in 71.3 ticks average" and "was ever scary" are different
  universes.

## 2. Pacing

- Real improvement over last iteration: all **36/36** matches resolve inside the
  200-tick cap, and the old plagues (rejection storms, 936-tick referee
  stalemates, live small-map stalls — skirmish now resolves live end-to-end,
  winner at tick 95, 76/76 commands) are gone. The engine stopped wasting my
  clock. Credit given.
- But pacing now punishes patience twice: the Turtle wins **less** (67% vs the
  Rusher's 100%) while taking **twice as long** (~95 ticks vs ~48). The slow,
  thoughtful style gets a worse outcome AND a longer shift to earn it. If I play
  turtle, I'm choosing the worst deal on the menu.
- **Telemetry gap:** last iteration's killer was 42% global standstill dead-air.
  This dossier reports **no idle/standstill metric at all**. You fixed what you
  measured and then stopped measuring it. I cannot verify pacing health from
  outcome aggregates alone — give me idle-% per cell next time.

## 3. Decision Richness

- The dossier convicts itself: "**AP budgets are non-binding**" at L1/L3.
  Non-binding budgets mean cast-everything-every-turn, identical menus each
  round, zero resource tension — through **24 of 36 cells** of the matrix. For a
  tactics game, that's the core promise left unfulfilled.
- Choices only start existing at **L7**, where constraints finally bite — and
  that's exactly where win rate collapses to **58%**. Read as a player:
  "decisions appear precisely when having them starts costing you." That is
  backwards. Decisions should be the fun part, not the tax bracket.
- Texture exists on paper — MP budgets range from **11/4 (Remilia)** to **10/7
  (Cirno)**, which reads as anchored-bruiser vs mobile-skirmisher identities —
  but no movement/positioning metrics are reported, so I can't confirm anyone
  ever used that mobility to make a play.

## 4. Fairness Across Playstyles

- **Faction fairness is genuinely repaired:** adversarial random fuzz now splits
  **3/3/3** across 9 matches. After the earlier one-faction-dominates era, this
  is the single most trust-restoring number in the dossier. The board no longer
  lies about who should win.
- **Playstyle spread is adequate in width, wrong in shape:** 67–100% win rates
  mean every archetype is viable-ish, but aggression strictly dominates — the
  Rusher beats the Turtle on every axis simultaneously (win% 100 vs 67, pace ~48
  vs ~95 ticks, damage high vs low). There is no trade-off, just a best way to
  play.
- **Tier fairness is inverted:** L7 players — who invested the most — win **25
  points less** than L1 players (**58% vs 83%**) in the exact same scenarios
  with no difficulty increase. Losing more because you got stronger is the
  fastest way to teach a human that progression is a scam. Part of that drop is
  admittedly a dumb-greedy-brain artifact (see §6), but the dossier itself
  concedes the design signal: "raw card-count grants are not monotonic power."

## 5. Ending Quality

- The good news: endings always arrive now. **36/36 inside 200 ticks**, no more
  turn-limit farces. An ending that reliably exists is a real upgrade.
- The bad news: an ending you can call at tick 0 isn't an ending, it's a
  formality. With 83% baseline and two 100% cells, ~33 of 36 matches end in
  routine, expected player wins. No upset data, no nail-biters, no margins.
- The only interesting ending available — the drain-boss grinding down a passive
  Turtle — is (a) from prior runs, and (b) running on a boss whose phase system
  exists but is unplugged (#95 pending). The best finale in the building hasn't
  been wired up.

## 6. Script-Boredom vs Human-Boredom (required flag)

- **Discount the L7 collapse, partially.** The 58% is partly a brain-heuristic
  artifact ("greedy max-damage brains retarget onto shorter-range finishers when
  adjacent, which kiting AI punishes"). A human wouldn't repeatedly faceplant
  into that trap. I'd mentally restore maybe half the gap — call true L7
  somewhere in the 58–70% band — which still leaves mastery under-rewarded, just
  less catastrophically.
- **Scripts cannot feel what ruins me.** A script is indifferent to winning 100%
  of the time, to identical menus every turn, and to watching the same
  deterministic cell produce the identical match on replay. Those three things
  are script-fine and human-intolerable — they are exactly where my boredom
  lives, and none of them show up in a win/tick/damage table.
- **Conversely, script suffering ≠ my suffering.** Zero rejections across 36
  matches, 0.00 rejection rate, clean resolution — that's engine hygiene, and I
  refuse to let hygiene inflate my satisfaction score. Last iteration taught me
  to separate "the log was clean" from "the game was good"; that lesson stands.
- **Determinism cuts both ways:** perfect determinism is a debugging blessing
  and a replayability funeral — a human playing the same cell twice is watching
  a movie they've already seen, and no number in this dossier captures that.

## 7. Score Justification

Last iteration I gave **3/10** for a match that spent 42% of its life frozen and
couldn't tell me who my teammates were. Both of those specific wounds look
treated: alliances are declared and honored in the matrix setup, factions split
evenly (3/3/3), everything ends, nothing rejects. The floor came up. But the
ceiling didn't: an 83% world with two 100% cells has no stakes, two-thirds of
the matrix has no real decisions (non-binding AP), earning a new card at L3
changes nothing (83%/71.3/14.8 — identical to L1 to every reported digit), and
getting the full kit at L7 makes me _lose more_. That's a playable game that
hasn't yet figured out how to be tense.

**SCORE: 5/10**

**TOP FIX:** Make AP budgets actually bind — cut budgets or raise spell costs
until players must skip casts every turn — and price kit grants against budget
so added cards at L7/L3 change the decision menu instead of just adding damage.
This one lever fixes the decision vacuum in 24/36 cells AND converts progression
from placebo (L3 ≡ L1) into felt power, because resource pressure is the root
cause the dossier itself names ("outcome-neutral… while AP budgets are
non-binding"). Runner-up, ship right behind it: plug the boss phases (#94→#95)
into Remilia so the one threatening entity can actually threaten.

**VERDICT:** A clean, honest engine now delivers matches that always end but
rarely matter — I win 83% of the time with menus that never run out of gas,
which is the polite cousin of the frozen screen I quit last time.
