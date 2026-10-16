Critic-panel finding #2 (both critics' top trust-killer). skirmish is described
as "2v2: Hakurei + Forest of Magic vs two Youkai Mountain Cirnos" but Hakurei
declares no faction relations and Forest↔Mountain rivalry doesn't involve it —
so the aggro matrix is a three-way FFA. Observed: Reimu opened by bombarding
Marisa for 30 straight ticks; the "teammates" fought each other before either
touched a Cirno. The Playtester Advocate ranks this the #1 distrust trigger
("the board looks 2v2, is secretly 1v1v2"); the Dofus Tactician calls the
lore-text/aggro mismatch "the disqualifier" for a nation-system game.

## Acceptance criteria

- [ ] Scenario seeding validates declared team structure against the faction
      relation graph at seed time; a scenario whose description claims teams but
      whose relation graph doesn't produce them fails to seed (hard error).
- [ ] Hakurei gains an explicit relation to Forest of Magic (Ally) so the
      skirmish/misty_lake descriptions match behavior.
- [ ] `is_hostile(a, b)` (or equivalent) is the single authority used by both
      spell targeting and any future aggro logic — no second source of truth.
- [ ] New unit test: in skirmish, Reimu's scripted policy cannot target Marisa
      while any Mountain entity lives (alliance respected).
- [ ] Replay skirmish: zero friendly-fire Damage events between entities of the
      same declared team.

## References

- character.rs factions(): Hakurei relations = &[]
- scenario.rs skirmish()/misty_lake() descriptions vs spawn factions
- Beat sheet t1-t19: Reimu→Marisa exchange before first Cirno contact
