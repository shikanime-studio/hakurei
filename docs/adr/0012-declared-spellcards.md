# ADR-0012: Declared spellcards, graze and cooldowns

Status: Accepted

Date: 2026-12-27

## Context

ADR-002 takes the combat loop from Dofus and uses Touhou as its theme. In play,
the theme never reached the spellcards. Enemies cast Perfect Freeze in about 60%
of their casts, players repeated their first card, and nothing a boss did asked
the party to move. Dodging a named pattern is what a Touhou fight is about, and
no rule expressed it.

A playtest on 2026-12-27 also found that bosses attacked their own guards,
because the two belonged to rival factions, and that a player who spends all
their AP won every fight at every level.

## Decision

Four rules are added to `hakurei-core`:

1. **Cooldowns.** A card can rest for a number of the caster's own turns. This
   is issue #175 without the leveled variants.
2. **Beams.** A card can hit a line from the caster through the target. This is
   the line-spell half of issue #176; obstacles and line of sight stay open.
3. **Declared cards.** Casting one marks its cells. It goes off when the
   caster's next turn starts, on whoever stands there then. It breaks if the
   caster loses 20% of its max HP, is frozen, enters a new phase or dies. A
   caster can hold one at a time.
4. **Graze.** Damage that lands next to an enemy of the caster without hitting
   it gives that enemy 1 AP on its next turn, up to 3.

The first two exist in Dofus. The last two do not, so this extends ADR-002: the
loop, the grid and the AP/MP economy stay as they are.

Enemies change with them. A boss and its guards share a faction. The server
moves an enemy once per turn and lets it cast one card, or two for a boss,
instead of giving it a single action. The AI leaves marked cells, and no longer
freezes a target that is immune or fires a shot that hurts its own side as much.
Since bosses and guards no longer fight each other, enemy HP drops from level 3
up, and guards have 70% of the HP of other mobs.

## Consequences

- `leveled_balance` still passes. It gives both sides one action per turn, so
  `live_pacing` now also checks fights at the pacing players meet.
- Difficulty comes from declared cards, not from more casts: with two casts for
  every enemy, a strong player lost most fights from level 3 up. Bosses declare
  early in the fight, and from level 5 up their declared cards hit up to 75%
  harder. Over all legal decks at levels 5 to 9, a simulated strong player wins
  90% of boss fights when they leave the marked cells and 68% when they don't.
  The default deck still won every one, with or without dodging, and the player
  never uses Push, so part of that loss comes from decks it plays badly. A player
  who takes one action per turn almost never beats a boss.
- Enemies therefore ease in a scenario the player keeps losing. From the second
  loss or draw, each one lowers them a tier and takes 20% off their HP and
  damage, up to three times. A win takes one step back. After four losses the
  one-action player wins at least 88% of every shipped fight.
  Fights without a boss stay easy for that player.
- A client has to draw the marked cells, or the player cannot see what to dodge.
- Battles saved before this change still load.
