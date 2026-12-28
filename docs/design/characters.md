# Character & Faction Bible (Touhou reskin)

> Data layer only (issue #5). Characters are **hardcoded** (2–3), no config file
> yet (`ponytail:` add config only if needed). Canon basis: `lore.md`.
> Acceptance (#5): Reimu/Marisa/Cirno distinct; each spellcard set non-empty;
> totals within AP budget.

## 1. Factions (youkai factions ↔ Dofus nations)

- **Hakurei:** Shrine / boundary keepers — Neutral arbiters (Hakurei Shrine).
- **Forest of Magic:** Magicians — Expansionist (Forest of Magic).
- **Youkai Mountain:** Tengu / kappa / oni — Militant (Youkai Mountain).
- **Scarlet Devil Mansion:** Remilia's household, with Meiling at its gate.
- **Unaligned:** On nobody's side. The fairies of Misty Lake, the residents of
  the Netherworld and Former Hell, and Komachi.

Relations: Forest of Magic ↔ Youkai Mountain are rivals; Hakurei is neutral (but
Reimu resolves incidents between them).

## 2. Characters

### Reimu Hakurei — class `Reimu`, faction `Hakurei`

- **AP budget:** 7, **MP budget:** 5.
- **Spellcard set** (non-empty, within budget):

| Spellcard           | AP cost | Range | AoE       | Effect    | Cooldown |
| ------------------- | ------- | ----- | --------- | --------- | -------- |
| Dream Seal          | 3       | 4     | Single    | 10 damage | none     |
| Hakurei/Yin Orb     | 4       | 2     | Radius(1) | 8 damage  | 1        |
| Evil-Expelling      | 3       | 1     | Cross     | 12 damage | 1        |
| Fantasy Seal — Push | 3       | 3     | Single    | push 2    | 2        |

### Marisa Kirisame — class `Marisa`, faction `Forest of Magic`

- **AP budget:** 8, **MP budget:** 4.
- **Spellcard set:**

| Spellcard    | AP cost | Range | AoE       | Effect              | Cooldown |
| ------------ | ------- | ----- | --------- | ------------------- | -------- |
| Master Spark | 5       | 6     | Beam(8)   | 15 damage           | 1        |
| Love Sign    | 3       | 3     | Single    | 9 damage            | none     |
| Stars        | 3       | 4     | Radius(1) | 7 damage            | 1        |
| Final Spark  | 5       | 6     | Beam(12)  | 30 damage, declared | 3        |

### Cirno — class `Cirno`, unaligned fairy of Misty Lake

- **AP budget:** 7, **MP budget:** 6.
- **Spellcard set:**

| Spellcard      | AP cost | Range | AoE       | Effect   | Cooldown |
| -------------- | ------- | ----- | --------- | -------- | -------- |
| Perfect Freeze | 3       | 3     | Radius(1) | freeze   | 2        |
| Icicle Fall    | 3       | 5     | Single    | 8 damage | none     |
| Cold Sign      | 2       | 2     | Cross     | 6 damage | none     |

A cooldown counts the caster's own turns: 1 is once per turn, 2 is every other
turn. A deck holds at most three cards, so Reimu and Marisa choose which one to
leave out.

## 3. Boss cards

Every phase of Remilia's fight brings one declared card, which rests for two
turns after it. The rest of her kits is in
`hakurei-content/src/boss_attachments.rs`.

| Phase | Declared card                       | Area      | Damage |
| ----- | ----------------------------------- | --------- | ------ |
| 1     | Heaven's Punishment "Star of David" | Radius(2) | 14     |
| 2, 3  | Divine Spear "Spear the Gungnir"    | Beam(12)  | 20     |
| 4     | "Scarlet Gensokyo"                  | Radius(3) | 18     |

From level 3, most bosses also hold a counter card. It is declared by itself
once the boss loses the HP below between two of her turns, and damage cannot
break it (ADR-0012). These are the numbers at levels 5 and 6. The HP is 10%
lower and the damage half at levels 3 and 4, and the HP rises to 120% by
level 9.

| Boss    | Counter card                          | HP lost | Area      | Damage |
| ------- | ------------------------------------- | ------- | --------- | ------ |
| Remilia | Curse "Curse of Vlad Tepes"           | 55      | Radius(2) | 17     |
| Meiling | Colorful Sign "Extreme Color Typhoon" | 40      | Radius(2) | 40     |
| Youmu   | Second Sword, Already Drawn (our own) | 45      | Radius(2) | 40     |
| Yuyuko  | Nobody Leaves the Table (our own)     | 45      | Radius(3) | 34     |
| Yuugi   | Now It Is a Party (our own)           | 45      | Radius(2) | 40     |
| Komachi | Overtime (our own)                    | 45      | Radius(2) | 34     |
| Mokou   | Ashes Stand Up Angry (our own)        | 45      | Radius(2) | 28     |
| Reisen  | Don't Look Now (our own)              | 40      | Radius(2) | 34     |
| Kaguya  | A Sixth Request (our own)             | 45      | Radius(3) | 34     |

## 4. Residents

These opponents belong to no chapter of the story. Their cards, with names of
our own, are in `hakurei-content/src/residents.rs`.

| Opponent | Where           | How they fight                                      |
| -------- | --------------- | --------------------------------------------------- |
| Momiji   | Youkai Mountain | Runs a duelist down and stays next to them          |
| Nitori   | Youkai Mountain | Keeps away, and declares a beam down the lane       |
| Yuugi    | Former Hell     | Pulls people close, hits hard there; boss, 2 phases |
| Parsee   | Former Hell     | Drains health and burns the ground people stand on  |
| Komachi  | Muenzuka        | Decides the distance, then mows; boss, 3 phases     |

## 5. Design notes

- Cooldowns, beams and lingering zones come from the Dofus baseline (ADR-002).
  Declared cards and graze come from Touhou (ADR-0012).
- `ponytail:` hardcoded characters. Add a config file (e.g. YAML/ron) only when
  balance tuning demands it.
- Range metric: **Chebyshev** for all cards above (diagonal = 1), per
  `data-model.md` §3.
