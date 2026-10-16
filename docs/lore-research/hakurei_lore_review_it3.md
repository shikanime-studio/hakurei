# Hakurei IT3 — Touhou Lore Critic Review

**Lens:** Touhou universe fandom · **Subject:** hakurei it3 (post #128 SDM
faction + #74 difficulty spread)

## 1. Faction Fidelity

**SDM as a distinct house (vs. lumping it into "Mountain") — CORRECT, and
overdue.** The Scarlet Devil Mansion is canonically its own sovereign location:
an isolated manor sitting by Misty Lake (TH06), _not_ on or under Youkai
Mountain. Remilia Scarlet is an independent power — a vampire who answers to no
mountain council (Tengu, gods of the mountain, etc.). Promoting SDM to a genuine
fourth faction (#128) with its own identity is the lore-faithful call. Keeping
it merged with "Mountain" would have been the lazy, wrong choice.

**SDM↔Mountain NEUTRAL — plausible, though under-explored.** Remilia's mansion
is its own polity, so a non-aggression / neutral stance toward the Mountain
faction is reasonable — they aren't allies, but there's no canon grudge either.
The relation holds. Minor caveat: the dossier files _Cirno_ (Mountain faction)
as a SDM flanker in bamboo_forest, yet Cirno is a fairy of Misty Lake, not a
mountain resident — a small canonical mismatch worth a dev note, but it doesn't
break the SDM↔Mountain NEUTRAL logic.

Enemy-axis composition (Mountain + SDM) is fine as a "non-Hakurei coalition,"
but note Hakurei↔Forest and SDM↔Forest both HOSTILE is consistent with the
player being the shrine-side alliance.

## 2. Spellcard / Character Flavor-as-Mechanics

We have **only kits, no spellcard names** in this matrix, so flavor is carried
entirely by stat budgets:

- **Reimu (7AP/5MP)** — balanced shrine maiden, slightly magic-leaning. Fits.
- **Marisa (8AP/4MP)** — aggressive glass-magician. Fits her "borrowed power"
  rush.
- **Cirno (7AP/6MP)** — highest MP of the cast; ice-fairy magic identity reads
  well.
- **Remilia (8AP/4MP)** — high-action bruiser vampire; aggressive, low-magic.
  Plausible.
- **Meiling (8AP/4MP)** — gatekeeper brawler, pure physical. Correct.

The budgets are _sensible_ but **flavorless**: no "Scarlet" motif, no
Fate/Red-Eyes identity, no Master Spark echo for Marisa. As a lore critic I rate
the kits "lore-plausible but spellcard-blind" — the characters are recognizable
by role, not by signature.

## 3. The phase_reach = 0 Gap

The Remilia 3-phase ceremony (#94 / #127) is defined at **110 / 66 HP
thresholds** via `boss_phases`. Yet **phase_reach = 0 in all 36 matches** —
Remilia never once crosses into phase 2, let alone phase 3.

This is a **lore-fidelity FAILURE, not acceptable.** In Touhou, a boss _is_ the
escalation: the whole dramatic contract is that as her HP falls she unveils new,
harder patterns — the spellcard sequence. A Remilia who dies (or wins) without
ever triggering her phases has betrayed the single most defining property of a
Touhou antagonist. The ceremony exists on paper (#94/#127) but is a dead feature
in play. The only way phase_reach stays 0 across _every_ match is that she
either never appears with enough HP to cross 110, or `boss_phases` simply isn't
firing. Either way the signature moment is never witnessed by the player.

(Note: #74 "difficulty spread" is also a no-op — L1/L3/L7 all sit at 81.2% win,
so the difficulty tiers don't differentiate. Not a lore sin, but it means the
one HARD scenario, bamboo_forest, is carrying all the real challenge.)

## 4. Cited Dossier Beats

- **#128** — SDM promoted to a real fourth faction (Scarlet Devil Mansion as
  independent house). Core of the faction-fidelity win.
- **#94 / #127** — Remilia's 3 canon boss phases at 110/66 HP, which the data
  shows are never reached (phase_reach = 0).
- **#74** — difficulty spread that, per the aggregate, produces an identical
  81.2% win at L1/L3/L7 (no actual spread).
- **bamboo_forest** — the designed HARD cell (Remilia 150HP + Cirno flanker),
  the first losable match at 75% / 3-of-12 losses.

## 5. Score, Fix, Verdict

- **Satisfaction score: 6 / 10** (Faction design solid +1; kits plausible +0.5;
  no spellcard flavor −1; phase_reach=0 lore betrayal −2; meaningless difficulty
  spread −1.5; rescued by bamboo_forest's genuine challenge +1.)
- **Highest-leverage fix:** Make Remilia's 3-phase ceremony actually _witnessed_
  — ensure she enters SDM matches at HP high enough (and that `boss_phases`
  fires correctly) so the 110/66 thresholds are crossed during play; a Touhou
  boss who never phases is the one thing this game cannot ship.

**Verdict:** A lore-faithful four-faction world let down by a dead Remilia
ceremony — fix the phase trigger and this becomes a true Touhou tactics game.
