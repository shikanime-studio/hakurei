# Character & Faction Bible (Touhou reskin)

> Data layer only (issue #5). Characters are **hardcoded** (2–3), no config file
> yet (`ponytail:` add config only if needed). Canon basis: `lore.md`.
> Acceptance (#5): Reimu/Marisa/Cirno distinct; each spellcard set non-empty;
> totals within AP budget.

## 1. Factions (youkai factions ↔ Dofus nations)

| Faction         | Theme                     | PvP role         | Canon basis (`lore.md`) |
| --------------- | ------------------------- | ---------------- | ----------------------- |
| Hakurei         | Shrine / boundary keepers | Neutral arbiters | Hakurei Shrine          |
| Forest of Magic | Magicians                 | Expansionist     | Forest of Magic         |
| Youkai Mountain | Tengu / kappa / oni       | Militant         | Youkai Mountain         |

Relations: Forest of Magic ↔ Youkai Mountain are rivals; Hakurei is neutral (but
Reimu resolves incidents between them).

## 2. Characters

### Reimu Hakurei — class `Reimu`, faction `Hakurei`

- **AP budget:** 10, **MP budget:** 6.
- **Spellcard set** (non-empty, within budget):

| Spellcard       | AP cost | Range | AoE       | Effect |
| --------------- | ------- | ----- | --------- | ------ |
| Dream Seal      | 3       | 4     | Single    | damage |
| Hakurei/Yin Orb | 4       | 2     | Radius(1) | damage |
| Evil-Expelling  | 3       | 1     | Cross     | damage |

Total AP if all cast: 10 (fits budget).

### Marisa Kirisame — class `Marisa`, faction `Forest of Magic`

- **AP budget:** 11, **MP budget:** 5.
- **Spellcard set:**

| Spellcard    | AP cost | Range | AoE       | Effect |
| ------------ | ------- | ----- | --------- | ------ |
| Master Spark | 5       | 6     | Cross     | damage |
| Love Sign    | 3       | 3     | Single    | damage |
| Stars        | 3       | 4     | Radius(1) | damage |

Total AP: 11 (fits budget).

### Cirno — class `Cirno`, faction `Youkai Mountain`

- **AP budget:** 9, **MP budget:** 7.
- **Spellcard set:**

| Spellcard      | AP cost | Range | AoE       | Effect |
| -------------- | ------- | ----- | --------- | ------ |
| Perfect Freeze | 4       | 3     | Radius(1) | freeze |
| Icicle Fall    | 3       | 5     | Single    | damage |
| Cold Sign      | 2       | 2     | Cross     | damage |

Total AP: 9 (fits budget).

## 3. Spellcard catalog (flat)

| Spellcard       | Class  | AP  | Range | AoE       | Effect |
| --------------- | ------ | --- | ----- | --------- | ------ |
| Dream Seal      | Reimu  | 3   | 4     | Single    | damage |
| Hakurei/Yin Orb | Reimu  | 4   | 2     | Radius(1) | damage |
| Evil-Expelling  | Reimu  | 3   | 1     | Cross     | damage |
| Master Spark    | Marisa | 5   | 6     | Cross     | damage |
| Love Sign       | Marisa | 3   | 3     | Single    | damage |
| Stars           | Marisa | 3   | 4     | Radius(1) | damage |
| Perfect Freeze  | Cirno  | 4   | 3     | Radius(1) | freeze |
| Icicle Fall     | Cirno  | 3   | 5     | Single    | damage |
| Cold Sign       | Cirno  | 2   | 2     | Cross     | damage |

These are the concrete inputs for #4 range/AoE tests (in-range hits expected
cells; out-of-range rejected).

## 4. Design notes

- Reskin-only: no mechanics beyond the Dofus loop (ADR-002).
- `ponytail:` hardcoded 3 characters. Add a config file (e.g. YAML/ron) only
  when a 4th+ character or balance tuning demands it.
- Range metric: pick **Chebyshev** for all cards above (diagonal = 1), per
  `data-model.md` §8 — switch per-card only if a later card needs Manhattan.
