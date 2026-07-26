# Touhou Lore Bible

> Canon reference for the Hakurei reskin. Grounds `gdd.md` and `characters.md`
> in real Touhou source material. Research notes (sources, honesty) at the end.

## 1. Gensokyo overview

- **Gensokyo** (幻想郷，"Land of Fantasy") is a preternatural land **sealed from
  the outside world**, inhabited by humans and _yōkai_ — legendary creatures
  from Japanese folklore, personified in the series as young women and girls in
  an anthropomorphic _moe_ style [W1].
- ZUN designed it as "a human village in some remote mountain recesses in
  Japan": it is a real plot of Japanese land separated by a barrier, a
  **bordering world** to the outside rather than a parallel universe [W1].
- History (per Wikipedia's summary of the print works) [W1]:
  - ~500 years before _Embodiment of Scarlet Devil_ (EoSD), the yōkai sage
    **Yukari Yakumo** developed the "boundary of phantasm and substance",
    favored by yōkai to protect the human/yōkai balance as human civilization
    grew.
  - The **Great Hakurei Barrier**, managed by past Hakurei shrine maidens, was
    constructed several decades before EoSD. It is described as a "**barrier of
    common sense**" — a logical barrier so strong not even yōkai can pass
    through it. Inside, magical and spiritual qualities prevail; outside
    (post-Meiji Japan), the unscientific is dismissed as superstition.
  - The Moon holds the **Lunar Kingdom**, sealed behind its own barrier the same
    way Gensokyo is, yet accessible from Gensokyo [W1].
- The series premise: supernatural **"incidents"** (異変) break the peace — a
  scarlet mist blots out the sun, winter refuses to end, the moon is replaced
  with a fake, a geyser spouts evil spirits. **Reimu Hakurei**, the miko of
  Hakurei Shrine, is "often tasked with resolving" them, joined by **Marisa
  Kirisame** after the second game [W1].
- **Design backbone:** _incident → investigate → confront culprit → resolve_ is
  the canonical quest arc, and maps 1:1 to the PvM dungeon loop (user story 6):
  each dungeon is one incident, its boss the instigator.

## 2. Regions / zones

Introduced-in column cites the game whose plot establishes the location
(verified via [W1] plot summaries unless marked _stable canon_).

| Region                        | Introduced in                        | Canon notes                                                              | Gameplay hook                                            |
| ----------------------------- | ------------------------------------ | ------------------------------------------------------------------------ | -------------------------------------------------------- |
| **Hakurei Shrine**            | TH01 (1997) [W1]                     | Reimu's shrine on the barrier's edge; where incidents come knocking      | Neutral hub; incident dispatch point; no PvP             |
| **Human Village**             | Windows era; central from TH13 [W1]  | Gensokyo's human settlement; site of religious rivalries and rumors      | Safe town; economy / rest; no PvP                        |
| **Forest of Magic**           | Stable canon (Marisa's home)         | Dense, poisonous forest favored by magicians                             | Marisa's haunt; magician faction territory (PvP)         |
| **Misty Lake**                | TH06 (2002), stable canon            | Fog-shrouded lake fronting the Scarlet Devil Mansion; Cirno's turf       | Early PvM ice locale; fairy mobs                         |
| **Scarlet Devil Mansion**     | TH06 (2002) [W1]                     | Vampire's mansion; scarlet mist incident; Sakuya Izayoi debuts here      | First real dungeon (scarlet mist incident); vampire boss |
| **Netherworld**               | TH07 (2003) [W1]                     | Realm of the dead (冥界); spring was stolen to feed its cherry tree      | Late-game PvM; ghost/spirit encounters                   |
| **Bamboo Forest of the Lost** | TH08 (2004) [W1]                     | 迷いの竹林; hides Eientei, refuge of Lunarian exiles; endless night      | Disorientation zone; maze-like tactical maps             |
| **Muenzuka / Sanzu River**    | TH09 (2005) [W1]; river stable canon | Mound of the nameless dead beyond the flower fields; Sanzu = death river | Boundary-of-death zone; judgment/boss themes             |
| **Youkai Mountain**           | TH10 (2007) [W1]                     | Home of tengu and kappa societies and the Moriya Shrine gods             | Militant faction territory (PvP); vertical maps          |
| **Former Hell / Underground** | TH11 (2008) [W1]                     | Geyser near the shrine spouts evil earth spirits from underground        | Deep endgame PvM; oni and vengeful spirits               |
| **Moon / Lunar Capital**      | TH08, invaded in TH15 [W1]           | Lunar Kingdom sealed behind its own barrier; Lunarians "purify"          | Expansion-tier raid zone                                 |

## 3. Characters by era

### Eras

- **PC-98 era (TH01–TH05, 1997–1998):** five games for the Japanese PC-98
  computer by Jun'ya "ZUN" Ōta. _Highly Responsive to Prayers_ (TH01, Aug 1997)
  debuts Reimu; danmaku ("bullet curtain") mechanics arrive in _Story of Eastern
  Wonderland_ (TH02, 1997); the era closes with _Mystic Square_ (TH05, Dec 1998)
  [W1].
- **Windows era (TH06+, 2002–):** _Embodiment of Scarlet Devil_ (Aug 2002) moved
  the series to Windows. Per ZUN the Windows games are a "**clean slate**" for
  canon, with carry-overs and references from PC-98 [W1]. The Spell Card system
  also dates from this era (see §5). We treat Windows-era canon as authoritative
  for the reskin.

### Hardcoded classes (issue #5, profiles in `characters.md`)

- **Reimu Hakurei** — miko of the Hakurei Shrine, series protagonist and
  incident resolver [W1]. Motif: yin-yang orbs, sealing amulets, purification
  needles; flight and boundary-adjacent powers (she partners with Yukari as the
  "Illusionary Barrier Team" in TH08 [W1]). Faction: Hakurei (neutral arbiter —
  she exterminates troublemakers on _every_ side). Spellcard flavor: seals,
  homing amulets, barriers → single-target and denial cards.
- **Marisa Kirisame** — human magician living in the Forest of Magic,
  deuteragonist, playable since TH02 [W1]. Motif: star- and love-themed magic,
  raw firepower, "borrowing" others' techniques; her signature is the massive
  laser **Master Spark** (stable canon; the fanbook _The Grimoire of Marisa_,
  2009, catalogs spell cards from her perspective [W1]). Faction: Forest of
  Magic. Spellcard flavor: long-range line/beam nukes.
- **Cirno** — ice fairy of the lake fronting the Scarlet Devil Mansion (stable
  canon; a TH06 stage boss). Star of _Fairy Wars_ (TH12.8), where she is the
  sole playable character with "the unique ability to **freeze bullets
  mid-air**" [W1]; also playable in TH09/TH12.3+. Famously the "strongest" (⑨)
  despite being a minor fairy. Faction: assigned to Youkai Mountain in this game
  (design choice — fairies are unaligned nature spirits in canon; noted as
  reskin liberty). Spellcard flavor: freeze / area control.

### Future class candidates (recurring figures, verified in [W1])

- **Yukari Yakumo** — yōkai sage of boundaries, co-founder of Gensokyo's
  barrier; frequent print-work character. Class hook: teleports/gaps →
  reposition and map-manipulation cards.
- **Sakuya Izayoi** — the Scarlet Devil Mansion's maid, debuts TH06, playable in
  several sequels. Class hook: knives + time manipulation → extra-action
  economy.
- **Remilia Scarlet** — the "Scarlet Devil", vampire mistress of the mansion
  (TH06 final boss; "Visionary Scarlet Devil Team" with Sakuya in TH08). Class
  hook: fate manipulation, lifesteal brawler; also the SDM dungeon boss.

## 4. Factions / power groups

Canon groups → PvP "nation" roles (per `characters.md` §1). Gensokyo runs on a
**balance of power** between humans, yōkai societies, and religious institutions
— TH13's plot is literally Shinto, Taoist, and Buddhist camps battling for
influence over the Human Village [W1]; TH10 is a shrine-vs- shrine faith
conflict. That canonical "competing institutions" pressure is the justification
for faction PvP.

| Group                               | Canon role                                                                 | Maps to (issue #5)             |
| ----------------------------------- | -------------------------------------------------------------------------- | ------------------------------ |
| **Hakurei Shrine**                  | Barrier keepers; Reimu resolves incidents for all sides [W1]               | Neutral arbiters (no side)     |
| **Magicians** (Forest of Magic)     | Independent spellcasters (Marisa, Alice, Patchouli) [W1]                   | Expansionist faction           |
| **Tengu / Kappa** (Youkai Mountain) | Organized mountain societies; tengu run press (Aya) [W1]                   | Militant faction               |
| **Moriya Shrine** (Youkai Mountain) | Rival shrine gods harvesting faith (TH10) [W1]                             | Militant faction sub-lore      |
| **Scarlet Devil Mansion**           | Vampire household: Remilia, Sakuya, Patchouli, Meiling [W1]                | Dungeon owner / future faction |
| **Netherworld** (Yuyuko, Youmu)     | Court of the dead (TH07) [W1]                                              | Late-game PvE authority        |
| **Oni / spirits of Former Hell**    | Exiled underground society (TH11) [W1]; yama judge the dead (stable canon) | Endgame PvE authority          |
| **Lunarians** (Lunar Capital)       | Isolationist moon civilization; invade in TH15 [W1]                        | Expansion antagonists          |

Faction-vs-faction PvP contests territory over the §2 regions (user story 7).
Only the three player factions in `characters.md` are live; the rest are
PvE/lore actors until a 4th class demands otherwise.

## 5. Spellcard system

Canon, per Wikipedia's description of the Windows-era games [W1]:

- The **Spell Card** (スペルカード) system, introduced with EoSD: "bosses fire
  danmaku patterns in a specific sequence as their health is depleted, with a
  health bar and **unique name for each attack** appearing on screen as it is
  used." Attacks are thus **discrete, named, sequenced abilities**.
- On the player side, the spell card doubles as the **bomb** — a powerful,
  limited-use, screen-clearing ability whose behavior depends on the chosen
  character/shot type [W1]. I.e. cards are per-character resources with distinct
  effects and costs.
- Bosses' spell cards are "a prolonged pattern of movements and shots that last
  until the player depletes the boss' health by a certain amount **or the time
  runs out**" [W1] — cards are bounded phases, not open-ended.
- Duels are formal and survivable: the same characters lose, reappear, and team
  up across games (e.g. former bosses becoming playable is a "series tradition"
  [W1]); spin-off fighting games are built entirely on "Spell Card projectile
  attacks" with ZUN authoring the card designs [W1]. The fuller duel-rule
  fiction (declared cards, danmaku as non-lethal beauty-contest combat, one card
  at a time) is elaborated in in-universe print works — _stable canon, not
  fetched live_ (Touhou Wiki blocked; see research notes).
- **Reskin justification:** a spell card is already canonically a _named,
  per-character ability with a bounded cost and a defined pattern/area_. Mapping
  **spellcard = ability with AP cost + range + AoE shape** (issues #4/#5) is a
  direct translation: AP = the limited resource, AoE shape = the danmaku
  pattern, the declaration ritual = the cast action in the turn order, and
  non-lethal formal dueling = respawn-friendly PvP.

## 6. Canon → game mapping table

| Canon                                   | Game element                                    |
| --------------------------------------- | ----------------------------------------------- |
| Gensokyo                                | The single authoritative `World` (ADR-001)      |
| Great Hakurei Barrier                   | World boundary; login = crossing the barrier    |
| Incident (異変)                         | PvM dungeon / boss encounter (user story 6)     |
| Incident resolver (Reimu's job)         | Player party running the dungeon                |
| Reimu / Marisa / Cirno                  | Hardcoded classes (issue #5)                    |
| Yukari / Sakuya / Remilia               | Future class candidates (§3)                    |
| Shrine / Magicians / Youkai Mountain    | Factions ↔ Dofus nations (issue #5)             |
| Faith / influence contests (TH10, TH13) | Faction-vs-faction territory PvP (user story 7) |
| Spell card (named, costed, bounded)     | Ability with AP cost + range/AoE (issues #4/#5) |
| Danmaku pattern                         | AoE shape on the tactical grid                  |
| Non-lethal formal duel                  | Respawn-friendly turn-based combat              |
| Region (§2)                             | Tactical-grid zone / dungeon locale             |

## Research notes (honesty section)

- **Reachable & used:** English Wikipedia, fetched live from this sandbox on
  2026-07-24 via `curl`:
  - [W1] <https://en.wikipedia.org/wiki/Touhou_Project> — series setting,
    Gensokyo/barrier history, era breakdown, per-game plot summaries
    (TH01–TH17+), spell card system description, character notes.
  - <https://en.wikipedia.org/wiki/List_of_Touhou_Project_games> — fetched; thin
    list page, little unique content used.
- **Blocked / unusable:**
  - `en.touhouwiki.org` — DNS-blocked in the sandbox ("Could not resolve host").
    Could not be scraped.
  - `touhou.fandom.com` — reachable but returns a Cloudflare challenge page; no
    content retrievable.
  - Wikipedia has no standalone articles for Reimu, Marisa, Gensokyo, etc. —
    those titles redirect to the main Touhou Project article.
- **Stable canon, not fetched live** (explicitly flagged where used above):
  Forest of Magic as Marisa's home, Misty Lake's location/Cirno's residence,
  Sanzu River as the river of death and the yama judging the dead, oni society
  in Former Hell, the detailed in-universe spell-card duel rules (from print
  works like _Perfect Memento in Strange Reign_). These are long-established,
  uncontroversial series facts; re-verify against Touhou Wiki once egress is
  opened. Nothing here is invented.
- **Deliberate reskin liberties:** Cirno assigned to the Youkai Mountain faction
  (canon fairies are unaligned); Netherworld/Former Hell framed as "late-game"
  (a game pacing choice, not canon).
- Everything here is **design input**; it changes no code. Characters are
  hardcoded per issue #5.
