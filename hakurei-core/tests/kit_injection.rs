//! Kit injection (#88): scenarios can field entities whose loadout differs
//! from their class table, via `spawn_entity_with_kit`.

use hakurei_core::world::character::{SpellEffect, Spellcard};
use hakurei_core::world::grid::{AoeShape, Coord};
use hakurei_core::world::types::{Command, Event, KitSpec};
use hakurei_core::world::{CIRNO, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU};

fn card(name: &'static str, dmg: u32) -> Spellcard {
    Spellcard {
        name,
        ap_cost: 3,
        range: 6,
        aoe: AoeShape::Single,
        effect: SpellEffect::Damage(dmg),
    }
}

#[test]
fn custom_kit_differs_from_class_table() {
    let mut w = hakurei_core::world::types::World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    // Cirno class table would give Freeze/Icicle/Cold Sign + (7,6); inject a
    // pure-damage kit with a tighter budget instead.
    w.spawn_entity_with_kit(
        1,
        CIRNO,
        FACTION_MOUNTAIN,
        Coord::new(3, 0),
        KitSpec {
            spellcards: vec![card("custom", 9)],
            budgets: (6, 4),
        },
    );
    let boss = &w.entities[&1];
    assert_eq!(boss.spellcard_set.len(), 1);
    assert_eq!(boss.spellcard_set[0].name, "custom");
    assert_eq!((boss.ap, boss.mp), (6, 4));

    // The injected kit is fully functional in the sim: cast it. (Entity 1 is
    // second in turn order, so end turns until its turn comes around.)
    let mut cur = w;
    for _ in 0..4 {
        if cur.active_entity == 1 {
            break;
        }
        let (next, _) = hakurei_core::world::sim::step(cur, Command::EndTurn);
        cur = next;
    }
    let (_, ev) = hakurei_core::world::sim::step(
        cur,
        Command::ApplySpellcard {
            caster: 1,
            card_index: 0,
            target: Coord::new(0, 0),
        },
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e, Event::Damage { amount: 9, .. }))
    );
}

#[test]
fn wrapper_default_still_matches_class_table() {
    let mut w = hakurei_core::world::types::World::new(10, 10);
    let e = w.spawn_entity(0, CIRNO, FACTION_MOUNTAIN, Coord::new(0, 0));
    // #296: spawn_entity defaults to tier 3, whose AP budget carries +1.
    assert_eq!(e.ap, 8);
    assert_eq!(e.mp, 6);
    assert!(e.spellcard_set.iter().any(|c| c.name == "Perfect Freeze"));
}
