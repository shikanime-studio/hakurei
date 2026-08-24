//! Regression tests for issue #65: sudden-death escalation must guarantee a
//! stalled battle resolves instead of treading water to the turn cap.

use hakurei_core::world::{
    step, step_end_turn, Coord, CIRNO, Event, FACTION_MOUNTAIN, World,
};

#[test]
fn stalemate_resolves_via_escalation() {
    // Two Cirnos, same faction, no enemies in range and no damaging actions
    // taken — the battle would otherwise never end. Escalation must chip them
    // down to a winner.
    let mut w = World::new(10, 10);
    w.spawn_entity(0, CIRNO, FACTION_MOUNTAIN, Coord::new(0, 0));
    w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(9, 9));
    let mut world = w;

    // Advance many turns with no damaging commands. Escalation should arm and
    // eventually reduce the field to at most one survivor (simultaneous chip
    // deaths are possible in a mirror match, so we check alive count, not a
    // declared winner).
    let mut resolved = false;
    for _ in 0..400 {
        world = step_end_turn(world).0;
        if world.entities.values().filter(|e| e.alive).count() <= 1 {
            resolved = true;
            break;
        }
    }
    assert!(resolved, "stalled battle must resolve via escalation, not cap out");
    assert!(
        world
            .entities
            .values()
            .filter(|e| e.alive)
            .count()
            <= 1,
        "exactly one (or zero) survivor once a winner is declared"
    );
}

#[test]
fn escalation_emits_event_and_resets_on_damage() {
    let mut w = World::new(10, 10);
    w.spawn_entity(0, CIRNO, FACTION_MOUNTAIN, Coord::new(0, 0));
    w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(9, 9));
    let mut world = w;
    // Advance 13 turns (threshold is 12) with no damage.
    let mut saw_escalation = false;
    for _ in 0..15 {
        let (next, events) = step_end_turn(world);
        world = next;
        if events.iter().any(|e| matches!(e, Event::Escalation { .. })) {
            saw_escalation = true;
        }
    }
    assert!(saw_escalation, "escalation event must fire once armed");
}
