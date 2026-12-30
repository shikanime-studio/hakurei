//! What a script decides for a combatant, as plain data (ADR-0020).
//!
//! The simulation never runs a script: whoever plays a battle does, before the
//! turn of the script's owner, and hands the answer to [`obey`]. So a battle
//! stays a pure function of what it is given, and a saved one holds everything
//! that its scripts know.

use crate::world::character::Spellcard;
use crate::world::grid::{Coord, chebyshev, in_bounds};
use crate::world::sim::declared_guard;
use crate::world::types::{DeclaredCard, EntityId, World};

/// The most numbers a script can remember.
pub const MAX_MEMORY: usize = 16;

/// The script of a combatant, saved with the battle.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Script {
    /// Which one, as `pack/script`.
    pub name: String,
    /// The cards it can declare beside those in the owner's hand. Their numbers
    /// follow the difficulty like all others.
    pub cards: Vec<Spellcard>,
    /// What it remembers from one turn to the next. Nothing else survives.
    pub memory: Vec<i64>,
}

/// The answer of a script for one turn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Orders {
    /// Replaces [`Script::memory`].
    pub memory: Vec<i64>,
    /// Declare this one of [`Script::cards`] at a cell, for no AP.
    pub declare: Option<(usize, Coord)>,
}

/// Do what the script of `actor` ordered as their turn began. A card that the
/// rules do not allow is not declared: out of range, on top of one that waits, or
/// in a turn that a freeze took away.
pub fn obey(mut world: World, actor: EntityId, orders: Orders) -> World {
    let bounds = (world.width, world.height);
    let Some(owner) = world.entities.get_mut(&actor).filter(|e| e.alive) else {
        return world;
    };
    // The freeze ends as the turn begins, and leaves this behind.
    let thawing = owner.freeze_immune && owner.ap == 0;
    let (pos, guard) = (owner.pos, declared_guard(owner.max_hp));
    let Some(script) = &mut owner.script else {
        return world;
    };
    script.memory = orders.memory;
    script.memory.truncate(MAX_MEMORY);
    let Some((index, target)) = orders.declare.filter(|_| !thawing) else {
        return world;
    };
    let Some(card) = script.cards.get(index).cloned() else {
        return world;
    };
    let waits = world.declared.iter().any(|d| d.caster == actor);
    if waits || !in_bounds(target, bounds) || chebyshev(pos, target) > card.range {
        return world;
    }
    let cells = card.aoe.cells(pos, target, bounds);
    world.declared.push(DeclaredCard {
        caster: actor,
        card,
        cells,
        guard: Some(guard),
    });
    world.tick += 1;
    world
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::character::{FACTION_HAKUREI, FACTION_SDM, REIMU, REMILIA};
    use crate::world::character::{SpellEffect, remilia_spellcards};
    use crate::world::sim::step_end_turn;

    fn world() -> World {
        let mut w = World::new(12, 12);
        w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(5, 5));
        let boss = w.spawn_entity(1, REMILIA, FACTION_SDM, Coord::new(8, 5));
        let mut card = remilia_spellcards().remove(0);
        (card.range, card.effect) = (4, SpellEffect::Damage(9));
        boss.script = Some(Script {
            name: "test/night".into(),
            cards: vec![card],
            memory: vec![],
        });
        w
    }

    fn declare(x: i32, y: i32) -> Orders {
        Orders {
            memory: vec![1],
            declare: Some((0, Coord::new(x, y))),
        }
    }

    #[test]
    fn a_declared_card_goes_off_a_turn_later() {
        let w = obey(world(), 1, declare(5, 5));
        assert_eq!(w.entities[&1].script.as_ref().unwrap().memory, [1]);
        assert_eq!(w.entities[&1].ap, world().entities[&1].ap, "for free");
        assert!(w.is_threatened(0, Coord::new(5, 5)));
        // One at a time.
        let again = obey(w.clone(), 1, declare(5, 5));
        assert_eq!(again.declared.len(), 1);
        let (w, _) = step_end_turn(w);
        assert_eq!(w.entities[&0].hp, 91);
    }

    #[test]
    fn the_rules_hold_for_scripts_too() {
        for orders in [
            declare(3, 5),
            declare(12, 5),
            Orders {
                declare: Some((1, Coord::new(5, 5))),
                ..Orders::default()
            },
        ] {
            assert!(obey(world(), 1, orders).declared.is_empty());
        }
        let mut thawing = world();
        let boss = thawing.entities.get_mut(&1).unwrap();
        (boss.ap, boss.freeze_immune) = (0, true);
        assert!(obey(thawing, 1, declare(5, 5)).declared.is_empty());
        let much = Orders {
            memory: vec![7; 99],
            declare: None,
        };
        let w = obey(world(), 1, much);
        assert_eq!(w.entities[&1].script.as_ref().unwrap().memory.len(), 16);
        // Nobody else gets a script this way.
        assert_eq!(obey(world(), 0, declare(5, 5)), world());
    }
}
