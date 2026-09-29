# Critic Review 2/3 — Genre-Veteran Tactician (AP/MP economy lens)

Scope: `hakurei-dossier-it1.md` — spell math, budget design, positioning
incentives, stall risk, progression economy.

## Spell math: dmg-per-AP audit

Every kit inverts Dofus pricing logic: **the shortest-range spell is the most
efficient**.

| Card                       | AP  | Range | dmg  | dmg/AP               |
| -------------------------- | --- | ----- | ---- | -------------------- |
| Remilia Scarlet Needle     | 3   | 1     | 13   | **4.33**             |
| Reimu Evil-Expelling       | 3   | 1     | 12   | **4.00**             |
| Meiling Colorful Sign      | 3   | 1     | 11   | 3.67                 |
| Reimu Dream Seal           | 3   | 4     | 10   | 3.33                 |
| Marisa Spark / Love Sign   | 5/3 | 6/3   | 15/9 | 3.00                 |
| Cirno Cold Sign            | 2   | 2     | 6    | 3.00                 |
| Meiling Jade Tower         | 5   | 1     | 14   | 2.80                 |
| Cirno Icicle Fall          | 3   | 5     | 8    | 2.67                 |
| Marisa Stars               | 3   | 4     | 7    | 2.33                 |
| Reimu Yin Orb              | 4   | 2     | 8    | 2.00                 |
| Meiling Rain Dragon        | 4   | 4     | 8    | 2.00                 |
| Remilia Fate Steal (drain) | 3   | 6     | 4    | 1.33 (2.67 swing/AP) |

Range-1 cards average ~3.9 dmg/AP; range-4+ cards average ~2.7. In Dofus, reach
is paid for out of efficiency; here melee is strictly superior per AP, so every
matchup collapses into adjacent slugfests as soon as MP allows. The one ranged
exception is Master Spark (3.0 at range 6, cross AoE) — the only correctly
priced spell in the game.

Full-dump burst ceilings: Reimu 30 dmg / 9AP, Marisa 33 / 11, Cirno 24 / 9,
Remilia 39 / 9, Meiling 33 / 9. Against observed avg player damage of **14.8**
(L1 aggregate), scripts are converting only **38–62% of their action economy** —
and with budgets this loose there's no penalty for leaving AP on the table,
which is exactly why scripts don't bother.

## Budget design: AP doesn't bind

Budgets are Reimu 10/6, Marisa 11/5, Cirno 10/7, Remilia 11/4, Meiling 11/5.
With top spells at 3–5 AP, every class dumps its full bar plus 0–2 leftover AP
on autopilot (Marisa hits 11 exactly: Spark+Love+Love). There is no sequencing
puzzle, no save-vs-spend tension — the dossier says it outright: tier grants of
a second card + AP discount "change nothing while AP budgets are non-binding."
When +1 card and cheaper casts move win% by literally zero, your core resource
is inert. HP pools tell the same story: Remilia at 220 HP vs ~25–39 dmg/turn
burst means ~6–9 turns of perfect focused fire minimum; with Fate Steal/Vampire
Bite sustain, resolution can't be attrition-driven — so what actually decides
games? The dossier never says. That's the scariest gap in it.

## Positioning incentives

MP band is 4–7 against max ranges of 6. Only Cirno (7 MP) can genuinely kite;
everyone else closes or dies by the efficiency gradient above. Result: rush
(Rusher, ~48 ticks, 100%) and turtle (67%, ~95 ticks) both beat the middle
(Generalist 100% but Casual only 67%) — both poles work, the mid-band is
degenerate, and the ONLY anti-passive pressure in the whole matrix is one cell
(Turtle-vs-SDM lost to Remilia's drain). Random fuzz shows an even 3/3/3 split,
but random brains can't perceive the melee-efficiency gradient, so that parity
validates faction symmetry, not positioning depth.

## Stall risk

Good news, clearly stated: all 36 matches resolve inside the 200-tick cap, zero
rejections post-#76/#110, skirmish live end-to-end at tick 95 (76/76). But the
stall vectors are structural, not fixed: Perfect Freeze is 5 AP of pure tempo
denial with no damage — freeze-chain locking is THE classic Dofus stall engine,
and this codebase has already seen two alternating Cirnos legally re-freezing.
No diminishing-return rule exists. Add PvP and drain sustain + freeze chains +
turtle pacing (~95 ticks = half the cap) is where you'll meet the cap again.

## Progression economy

L1 → L3 is outcome-neutral (identical 83% / 71.3 ticks / 14.8 dmg): dead grant.
L7 → 58%: raw card count is _negative_ power under greedy retargeting — the
dossier honestly flags this, credit where due. Progression currently touches
neither binding constraint (AP isn't binding, HP dwarfs output), so tiers can't
matter until one does. TH06→TH15 campaign spine and 9 zones give content cadence
a home; the power curve to hang on it doesn't exist yet.

## Script-boredom vs human boredom

- Avg 71.3 ticks "resolves inside cap" reads as healthy telemetry; a human quits
  around tick 30–40 of a 95-tick turtle game. Scripts cannot be bored by pace;
  humans are the pacing bottleneck.
- Zero rejections and non-binding AP mean scripts never experience decision
  poverty. A human notices their rotation locked in by turn 3; the script plays
  the identical turn forever and reports no complaint. The 38–62% utilization
  spread IS that boredom, measurable.
- Conversely, the L7 finisher-retargeting artifact is script noise that humans
  would weaponize deliberately into a dominant strategy — what degrades AI win
  rates will flatten human kit identity.
- And the headline 83% player win rate flatters the design because the Mountain
  AI's passivity patterns (#110 live mob-passivity) punish themselves harder
  than any human opponent would.

SCORE: 5/10

TOP FIX: Make AP bind again — cut budgets to ~6–7 AP or reprice spells up so a
turn affords ~2 casts with real leftovers, then verify L3 > L1 empirically; the
non-binding budget is upstream of the dead progression, the flat rotations, AND
the shallow positioning band.

VERDICT: Hakurei's combat math is clean, honest, and stall-hardened, but its
central resource is inert — with 10–11 AP against 2–5 AP spells every turn plays
itself, and until the budget binds neither progression nor positioning can mean
anything.
