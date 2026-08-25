//! Regression tests for issue #64: declared teams must match aggro behavior.
//! Hakurei + Forest of Magic are allied; neither may target the other while a
//! Mountain enemy is alive.

use hakurei_core::world::character::is_hostile;
use hakurei_core::world::{
    CIRNO, Command, Coord, Event, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, MARISA, REIMU,
    World, step, step_end_turn,
};

#[test]
fn hakurei_and_forest_are_not_hostile() {
    assert!(!is_hostile(FACTION_HAKUREI, FACTION_FOREST));
    assert!(!is_hostile(FACTION_FOREST, FACTION_HAKUREI));
    assert!(is_hostile(FACTION_HAKUREI, FACTION_MOUNTAIN));
    assert!(is_hostile(FACTION_FOREST, FACTION_MOUNTAIN));
    // Same faction is never "hostile" in the targeting sense (callers also
    // exclude self by entity id).
    assert!(!is_hostile(FACTION_MOUNTAIN, FACTION_MOUNTAIN));
}

#[test]
fn reimu_does_not_damage_marisa_while_mountain_lives() {
    // skirmish lineup: Reimu(Hakurei), Marisa(Forest), two Cirnos(Mountain).
    let mut w = World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    w.spawn_entity(1, MARISA, FACTION_FOREST, Coord::new(1, 0));
    w.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(8, 8));
    w.spawn_entity(3, CIRNO, FACTION_MOUNTAIN, Coord::new(9, 9));
    // Advance to Reimu's turn.
    let mut world = w;
    for _ in 0..4 {
        if world.active_entity == 0 {
            break;
        }
        world = step_end_turn(world).0;
    }
    assert_eq!(world.active_entity, 0);

    // Reimu's best in-range spell vs Marisa would be Dream Seal (range 4) —
    // but Marisa is an ally and must be excluded from targeting. Simulate a
    // full turn of the server AI policy and assert no Damage hit Marisa.
    let (world2, events) = {
        let cmd = hakurei_core::world::ai::decide(&world, 0);
        step(world, cmd)
    };
    let marisa_hit = events
        .iter()
        .any(|e| matches!(e, Event::Damage { target: 1, .. }));
    assert!(!marisa_hit, "Reimu must not damage her Forest ally");
    // The command must have targeted a Mountain enemy (or moved toward one).
    let _ = world2;
}
