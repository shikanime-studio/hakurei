## Goal

Ship the campaign: the whole Touhou series reframed as one MMORPG arc — "what if
Gensokyo were an MMO tactical shooter" — delivered chapter-by-chapter through
the content pipeline.

## Design reflection (the pitch)

Touhou canon is already an MMO quest log: **incident → investigate → confront
culprit → resolve** (lore §1 backbone), one incident per game. Each Windows-era
title becomes a campaign chapter; each chapter's boss becomes its final
spellcard duel:

| Chapter | Game | Incident          | Region           | Culprit/boss           |
| ------- | ---- | ----------------- | ---------------- | ---------------------- |
| 1       | TH06 | Scarlet mist      | Misty Lake → SDM | Remilia                |
| 2       | TH07 | Stolen spring     | Netherworld      | Yuyuko                 |
| 3       | TH08 | Eternal night     | Bamboo Forest    | Kaguya/Mokou duel ring |
| 4       | TH10 | Faith war         | Youkai Mountain  | Kanako/Sanae           |
| 5       | TH11 | Geyser            | Former Hell      | Utsuho                 |
| Raid    | TH15 | Lunarian invasion | Lunar Capital    | Junko/Sagume           |

"Tactical **shooter**" made literal: bosses fight in **named, sequenced, bounded
spellcard phases** (lore §5) — generalize the sudden-death/escalation mechanic
(PR #67) into a phase system: at HP thresholds the boss declares its next card
and the AoE pattern escalates. Danmaku-as-AoE is already our model; phases make
fights read like the games.

## Slice plan

1. **Chapter framework**: ordered chapters, per-chapter prerequisites, boss
   phase definitions — all data in the content crate.
2. **Phase system in sim**: `BossPhases { hp_thresholds: [..], cards: [..] }`
   consumed by `ai::decide`; pure + deterministic + unit-tested.
3. **Chapter 1 vertical slice** (TH06): travel Shrine → Lake → SDM (uses open-
   world zones), fairy mobs → Cirno mini-boss → Remilia 3-phase duel. Reuses
   existing entities where possible (Cirno, Remilia exist).
4. Later chapters arrive as pure content drops once 1–3 are proven.

## Acceptance

A player travels the chapter-1 path, defeats the phased Remilia duel, and sees
chapter 2 marked available. Phase transitions fire at exact HP thresholds in
in-process tests; `population_playtest` still green.

## Dependencies

Content crate → open-world zones → progression (XP gates chapter entry). This
issue is the umbrella that gives all of them a direction.
