# Game Design Document (Gameplay)

> Single-universe Touhou MMO with Dofus-like tactical combat. Maps spec issue #1
> user stories to mechanics; builds on issues #3 (turn engine), #4 (grid), #5
> (characters/factions). Combat model constrained to Dofus (ADR-002).

## User-story coverage (issue #1)

1. Log into one shared Gensokyo → single authoritative sim (ADR-001).
2. Create a Touhou character (class + spellcard set) → #5.
3. Turn-based tactical combat on an isometric grid → #4.
4. AP/MP economy per turn → #3.
5. Equip/learn spellcards → #5.
6. PvM dungeons vs. youkai bosses → dungeon zones (`lore.md`).
7. Faction-vs-faction PvP → #5 factions.
8. Character progression persists → deferred (ADR-004).
9. One authoritative sim for all players → ADR-001.
10. Reuse Dofus combat model → ADR-002.

## 1. Vision & pillars

- **One Gensokyo.** All players share the same world state (ADR-001).
- **Tactical depth via AP/MP.** Every turn is a meaningful spend decision (#3).
- **Touhou reskin, not a generic setting.** Characters ↔ classes, spellcards ↔
  spells, factions ↔ nations (ADR-002). Canon basis in `lore.md`.

## 2. Core loop

```text
log in → enter Gensokyo → meet players (presence) →
enter tactical battle (PvM dungeon / PvP faction) →
spend AP/MP on spellcards (turn engine #3 + grid #4) →
resolve battle → gain progression → persist (deferred ADR-004)
```

## 3. Combat model (Dofus baseline, ADR-002)

- Turn-based, **isometric tactical grid** (#4).
- Explicit **turn order**; each combatant acts in sequence.
- **AP/MP economy** (#3): a per-turn budget; AP spends on actions (spellcards),
  MP spends on movement.
- **Spellcard range + AoE** (#4): each spellcard has range, an area shape, and
  an AP cost.

## 4. AP/MP economy (#3)

- Each turn grants a fixed AP and MP budget (per class, see `characters.md`).
- A legal command spends AP (cast) or MP (move); overflow is **rejected** with
  `Event::Rejected` and no state change.
- Property invariant: from the same seed, a legal command yields identical
  resulting state across runs; an illegal command leaves state unchanged.

## 5. Spellcards (#4, #5)

- A spellcard = an equippable ability (Dofus "spell" reskin). Fields: AP cost,
  range, AoE shape, effect. See `data-model.md` §6.
- Players equip/learn a subset of their class's spellcard set (#5).

### What a turn with spellcards asks

- **Cooldowns** make the strongest card a decision instead of a habit.
- **Declared cards.** A boss names its big card one turn early and marks the
  cells it will hit. The party can walk out, or break the card by dealing 20% of
  the caster's max HP, freezing it or pushing it into its next phase.
- **Graze.** Every attack that passes right next to an enemy of the caster gives
  that enemy 1 AP for its next turn, up to 3. Standing at the edge of a pattern
  pays more than running away from it.
- **Beams** start at the caster and run through the target, so lining enemies up
  matters, and so does keeping allies out of the line.

ADR-0012 records why these rules exist and what they changed in the balance.

## 6. Characters as classes (#5)

- Reimu / Marisa / Cirno are distinct **classes**: each is a spellcard set +
  faction membership. Class defines the kit; progression (later) widens it.

## 7. Factions (#5, user story 7)

- Youkai factions replace Dofus nations. Faction-vs-faction PvP contests
  territory (zones from `lore.md`). Faction list in `characters.md` §1.

## 8. Progression & persistence

- Continuous across sessions (user story 8) — **deferred** to ADR-004
  (Postgres).
- Greyboxing: world resets on restart; `step` is unchanged by the eventual
  persistence layer.

## 9. PvM / PvP

- **PvM:** youkai-boss dungeons set in Gensokyo regions (`lore.md` zones).
- **PvP:** faction territory contests on the tactical grid.

## 10. Out of scope / open (issue #1)

- Networking model: authoritative server + thin client assumed (ADR-001/005).
- Persistence backend: deferred (ADR-004).
- Art/asset pipeline for the Touhou reskin: out of engineering scope.
