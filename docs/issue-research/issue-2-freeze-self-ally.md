## Problem

`Perfect Freeze` (4 AP, radius-1) applies `Freeze` to every entity in the AoE
including the caster and allies. Beat sheet `t21`: `FREEZE e0, e3, e1, e2` —
`e2` freezes itself (`e2`) and its ally (`e3`). Combined with two
offset-initiative Cirnos this is the mechanism behind the chain-lock (see linked
freeze-dead-slot issue). AoE control that denies the caster's own value and its
ally is exactly the self-net-lock class Dofus patched out years ago.

Critic-panel convergence: Touhou Lore (#2 character assassination), Dofus
Tactician (#1), Playtester Advocate (#2) all flag self/ally freeze.

## Acceptance

- [ ] `SpellEffect::Freeze` AoE application excludes the caster.
- [ ] AoE Freeze excludes entities sharing the caster's faction (allies).
- [ ] In-process sim: a `Perfect Freeze` cast never emits `FREEZE` for the
      caster or its allies.
- [ ] Beat sheet on skirmish: no self/ally `FREEZE` lines.

## References

- Beat sheet: `C:/Users/shika/beat-sheet.txt` (t21 FREEZE e0,e3,e1,e2)
- Engine notes: `hakurei-engine-notes.md` (Perfect Freeze radius-1 hits ALL
  including caster + allies)
