# Hakurei Lore Critic Review — Iteration 2 (Re-review)

**Filed by:** The Touhou Lore Critic — shrine-wire regular, EoSD survivor, owner
of every printed spellcard guide **Basis:** `hakurei-dossier-it2.md`,
cross-checked against source (`hakurei-content/src/boss_attachments.rs`,
`hakurei-core/src/world/sim.rs`) and Touhou Wiki spellcard tables. My prior
review: `hakurei_lore_review_it1.md` (6/10).

---

I gave this 6/10 last time because the marquee boss was a stat-block wearing a
spellcard costume and Gensokyo had been flattened into Hakurei-plus-Forest
versus a generic Mountain. One of those complaints has been addressed, and I
verified it under the hood rather than trusting the dossier. The other was
ignored entirely.

## 1. The Spellcard Ritual — FIXED, and genuinely (not cosmetically)

My it1 top fix asked for #94's boss phases to be attached to the Remilia/SDM
duel. Done — and I pulled on the threads before applauding:

- **Verified in source:** `remilia_sdm_phases()` attaches
  `hp_thresholds: [110, 55]` to the 220HP SDM boss;
  `sim.rs::check_phase_transition` runs after _any_ HP mutation, swaps the
  entity's `spellcard_set` forward-only, and emits `Event::PhaseChanged`.
  Deterministic, exactly as the dossier advertises. Unit tests cover both
  attachment and threshold-crossing in combat.
- **The phases are real mechanics, not costume swaps.** Each phase _replaces her
  card set_:
  - P0 **"Scarlet Devil"** (≥110): base trio — Fate Steal 3/6/Drain4, Scarlet
    Needle 3/1/13, Vampire Bite 5/1/R1/Drain6.
  - P1 **"Queen of the Night"** (<110): [Fate Steal, Scarlet Needle].
  - P2 **"Vampire Kiss"** (<55): [Scarlet Needle, Vampire Bite Radius-1/Drain6].

  Drain-poke opener → tight needle pressure → radius-1 AoE lifesteal ender is a
  _correct vampire arc_: she gets closer, meaner, and hungrier as she bleeds.
  Punishing passive play via escalating drain is exactly what a 500-year-old
  apex predator should do. This is the flavor→mechanic translation done right.
- **Name audit** (against the Wiki spellcard tables): "Scarlet Devil"
  (紅魔「スカーレットデビル」) ✓ real card, IaMP/IN/SWR. "Vampire Kiss"
  (バンパイアキス) ✓ real Remilia kit — though technically a Soku alternate
  _skill_, not a spellcard; I'll allow it. "Queen of the Night" ✗ — canon
  is 夜符「クイーン・オブ・ミッドナイト」, _"Queen of Midnight."_ Near-canon
  paraphrase; the person who owns every printed guide circled the wrong title in
  red pen.
- **Deductions:** the attachment is a single hard-coded entity check — exactly
  one boss in the whole campaign carries phases. Cirno and every other chapter
  boss is still static-kit. No dual-language titles, no declaration etiquette
  surfaced anywhere in the data layer. And P1's own doc comment claims "Needle
  burst at close range" while the kit keeps range-6 Fate Steal — comment drift
  that hides a missed opportunity to make P1 a pure needle phase.

**Ritual score: 2 → 6/10.**

## 2. What Wasn't Fixed — the Structural Heresy, Now Source-Confirmed

My top fix had **two halves**. Only the first shipped, and the dossier's
"changes since iteration 1" section is silent about the second.

- **The SDM boss qualifies for phases via `e.faction == FACTION_MOUNTAIN`.**
  Read that again: the mistress of a lakeside vampire mansion — TH06's actual
  antagonist, whose incident is the scarlet mist — is _coded as Youkai
  Mountain_. The it1 "Mountain-as-universal-enemy" critique wasn't just dossier
  shorthand; it's load-bearing data. They dressed the right villain in canon
  spellcards and left her wearing the wrong faction's jersey underneath.
- Worse, the engine notes confirm **FACTION_HAKUREI declares no relations at
  all** — Reimu treats her scenario-described ally Marisa as an enemy, and
  skirmish's "2v2" opens as a Reimu-versus-Marisa artillery duel. The
  "Hakurei+Forest alliance" is a press release, not a relationship graph. Only
  Forest↔Mountain are rivals in data.
- The campaign framework is still TH06→TH15 against one generic foe; per-game
  canonical antagonists (Remilia → Yukari/Yuyuko → Eientei → tengu) remain
  flattened into "Mountain."
- **Remilia's dual role** (playable class REMILIA _is_ also the boss class, same
  kit) — never reconciled, still muddled.

**Faction/worldbuilding score: 3/10, unchanged.**

## 3. Balance & Progression, From the Lore Seat

- **Binding AP budgets** (Reimu 7/5, Marisa 8/4, Cirno 7/6, Remilia 8/4):
  cast-vs-move is now a real trade-off, and L7 sits at 83% alongside L1/L3 —
  progression is monotonic. This retroactively confirms my it1 read that L7's
  58% was greedy-brain artifact, not design failure: with binding budgets,
  fuller kits change _decisions_. Good.
- **L1 ≡ L3 is still numerically identical** (83% / 65.1 ticks / 14.7 dmg for
  both). The dossier admits it. A human who ground to L3 for a second card finds
  zero outcome delta — the hollow-progression complaint from it1 stands.
- **83% win rate for every archetype at every tier.** Nobody loses to Gensokyo.
  Even the three-phase vampire can't take a game off a kiting scripted brain. A
  Touhou game where the scarlet devil threatens nobody is a museum exhibit of
  her.
- Meiling's budget update is "pending" — the tuning pass is incomplete (minor).

## 4. Score

**SCORE: 7/10.**

- _Spellcard naming:_ 8/10 (phase titles nearly all canon; Fate Steal / Yin Orb
  / Rain Dragon slips untouched).
- _Flavor→mechanic:_ 8/10 (phase-gated escalation is genuinely right; fate
  mechanic still absent from Fate Steal despite fate manipulation being her
  literal canonical ability).
- _Faction/worldbuilding:_ 3/10 (unchanged, now confirmed in data — Remilia is
  FACTION_MOUNTAIN; Hakurei has no relations).
- _Spellcard ritual:_ 6/10 (real, deterministic, mechanically distinct — but one
  boss, no ceremony dressing).

**TOP FIX:** Re-anchor the faction graph in data — give the Scarlet Devil
Mansion its own faction (and per-chapter antagonists beyond it, reserving
Mountain for TH10+), declare the Hakurei↔Forest alliance relations the engine
currently omits — then extend the phase system past its one hard-coded entity to
every chapter boss, so the ceremony Remilia just received becomes the
franchise-wide ritual it deserves to be.

**VERDICT:** Hakurei iteration 2 finally stages the spellcard ceremony —
verified in source, mechanically distinct, canon-titled within a syllable of its
life — yet still marches its correctly-costumed villains onto the wrong
battlefield under a fictional alliance, honoring the ritual while misnaming the
war.
