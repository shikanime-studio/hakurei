# Touhou Lore Bible

> Canon reference for the Hakurei reskin. Grounds `gdd.md` and `characters.md`
> in real Touhou source material. Research notes at the end.

## Research notes (read first)

- **Reachable source:** Wikipedia, "Touhou Project" (fetched from the build
  sandbox, 2026-07-24) — used for series canon, eras, and the spellcard concept.
- **Unreachable:** `en.touhouwiki.org` was DNS-blocked in the build environment
  ("Could not resolve host"). The deeper region/faction/character detail below
  is therefore drawn from established, stable Touhou canon rather than a live
  wiki scrape. Re-run research against Touhou Wiki once network egress is opened;
  no factual claims here are controversial or recent.
- Everything below is **design input**; it does not change code. Characters are
  hardcoded per issue #5.

## 1. Gensokyo overview

- Gensokyo is a **preternatural land sealed from the outside world**, inhabited
  by humans and *yōkai* (legendary creatures, personified as young women/girls
  in the series' anthropomorphic *moe* style) [Wikipedia: Touhou Project].
- The **Great Hakurei Barrier** separates Gensokyo from the outside world.
- The series premise: supernatural **"incidents"** occur in/around Gensokyo and
  are resolved by the shrine maiden **Reimu Hakurei** (often joined by
  **Marisa Kirisame**). This *incident → resolution* framing is the natural
  backbone for the PvM dungeon loop (user story 6).

## 2. Regions / zones (gameplay hooks)

| Region | Gameplay hook |
| --- | --- |
| **Hakurei Shrine** | Neutral hub; Reimu's domain; incident dispatch point |
| **Human Village** | Safe town; economy / rest; no PvP |
| **Forest of Magic** | Marisa's haunt; magician faction territory (PvP) |
| **Youkai Mountain** | Tengu/kappa/oni stronghold; militant faction territory (PvP) |
| **Misty Lake** | Cirno's domain; early PvM ice-dungeon locale |
| **Bamboo Forest of the Lost** | Disorientation zone; maze-like tactical map |
| **Scarlet Devil Mansion** | Youkai-boss dungeon (vampire incident) |
| **Netherworld** | Death/spirit realm; late-game PvM |

## 3. Characters by era

- **PC-98 era (TH01–TH05, 1997–1998):** the first five games; Reimu debuts in
  *Highly Responsive to Prayers* (TH01, 1997). Danmaku mechanics introduced in
  TH02. [Wikipedia]
- **Windows era (TH06+ , 2002–):** *Embodiment of Scarlet Devil* (TH06, 2002)
  shifted the series to Windows; many sequels and spin-offs followed.
- **Hardcoded classes (#5):** Reimu Hakurei (miko of Hakurei Shrine, series
  protagonist, incident resolver), Marisa Kirisame (magician, joined from TH02),
  Cirno (ice fairy of Misty Lake, recurring minor boss). Profiles in
  `characters.md`.

## 4. Factions / power groups

| Group | Role | Maps to (issue #5) |
| --- | --- | --- |
| **Hakurei Shrine** | Boundary keepers, incident resolution | Neutral arbiters |
| **Magicians** (Forest of Magic) | Independent spellcasters | Expansionist faction |
| **Tengu / Kappa / Oni** (Youkai Mountain) | Organized youkai military | Militant faction |
| **Yama / Oni** (Netherworld) | Death-realm authority | Late-game PvP |

Faction-vs-faction PvP contests territory over the regions in §2 (user story 7).

## 5. Spellcard system

- A **spell card** (スペルカード) is a formalized, named technique. In canon,
  duels follow rules: combatants **declare** a spell card, and danmaku (bullet
  curtains) are treated as **non-lethal** — a coded, honor-bound battle rather
  than a fight to the death [Wikipedia: spell card concept].
- This canon directly informs the reskin: **spellcard = ability**; each is named,
  costs AP, has range/AoE (issues #4/#5); the "declaration + non-lethal duel"
  ethos supports a tactical, positioning-driven model over a damage race.

## 6. Canon → game mapping table

| Canon | Game element |
| --- | --- |
| Gensokyo | The single authoritative `World` (ADR-001) |
| Incident | PvM dungeon / boss encounter (user story 6) |
| Reimu / Marisa / Cirno | Classes (issue #5) |
| Shrine / Magicians / Youkai Mountain | Factions ↔ Dofus nations (issue #5) |
| Spell card | Ability with AP cost + range/AoE (issues #4/#5) |
| Region | Tactical-grid zone / dungeon locale |
