//! Regression tests for issue #63: Perfect Freeze must not chain-lock the
//! battle, and must never hit the caster or the caster's faction allies.

use hakurei_core::world::{
    CIRNO, Command, Coord, Event, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, MARISA, REIMU,
    StatusKind, World, step, step_end_turn,
};

/// Build a 10x10 world: Reimu (Hakurei), Marisa (Forest), two Cirnos (Mountain).
/// Mirrors the skirmish lineup.
fn four_unit_world() -> World {
    let mut w = World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    w.spawn_entity(1, MARISA, FACTION_FOREST, Coord::new(0, 1));
    w.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(8, 8));
    w.spawn_entity(3, CIRNO, FACTION_MOUNTAIN, Coord::new(9, 9));
    w
}

#[test]
fn freeze_excludes_caster_and_ally() {
    // Cirno#1 freezes the radius around her own tile. Caster (e2) and her
    // same-faction ally (e3) must NOT be frozen.
    let w = four_unit_world();
    let (w2, _events) = step(
        w,
        Command::ApplySpellcard {
            caster: 2,
            card_index: 0, // Perfect Freeze
            target: Coord::new(8, 8),
        },
    );
    assert!(
        !w2.entities[&2].is_frozen(),
        "caster must not freeze itself"
    );
    assert!(
        !w2.entities[&3].is_frozen(),
        "faction ally must not be frozen"
    );
}

#[test]
fn freeze_immune_prevents_immediate_rechain() {
    // Manually freeze e0, advance to its turn (thaws + grants immunity), then
    // have a Cirno target e0 again — it must NOT be re-frozen.
    let mut w = four_unit_world();
    w.entities
        .get_mut(&0)
        .unwrap()
        .statuses
        .push(StatusKind::Frozen);
    let mut world = w;
    for _ in 0..4 {
        world = step_end_turn(world).0;
        if world.active_entity == 0 {
            break;
        }
    }
    assert_eq!(world.active_entity, 0);
    assert!(!world.entities[&0].is_frozen(), "e0 thawed on its turn");
    assert!(
        world.entities[&0].freeze_immune,
        "e0 immune the turn after thaw"
    );

    // Cirno#1 tries to re-freeze e0 from range.
    let e0_pos = world.entities[&0].pos;
    let (w3, events) = step(
        world,
        Command::ApplySpellcard {
            caster: 2,
            card_index: 0,
            target: e0_pos,
        },
    );
    assert!(
        !w3.entities[&0].is_frozen(),
        "immune target cannot be re-frozen immediately"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::StatusApplied { target: 0, .. })),
        "no StatusApplied for the immune entity"
    );
}

#[test]
fn frozen_turn_fast_forwards_without_zero_slot() {
    // A frozen entity's TurnStarted must not carry a permanent ap=0/mp=0 slot;
    // after thawing it returns to a full budget on its next real turn.
    let mut w = four_unit_world();
    w.entities
        .get_mut(&0)
        .unwrap()
        .statuses
        .push(StatusKind::Frozen);
    let mut world = step_end_turn(w).0; // advances off the frozen e0
    // Advance until e0 is active on a real (non-thaw) turn: active and ap>0.
    for _ in 0..8 {
        if world.active_entity == 0 && world.entities[&0].ap > 0 {
            break;
        }
        world = step_end_turn(world).0;
    }
    assert_eq!(world.active_entity, 0);
    let e = &world.entities[&0];
    assert!(!e.is_frozen());
    assert!(e.ap > 0 && e.mp > 0, "thawed entity has a real turn budget");
}
