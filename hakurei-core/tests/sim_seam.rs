//! Sim-seam tests: determinism + illegal-command rejection + AP/MP economy
//! (issues #2, #3).
//!
//! All tests are in-process; no server or actor required (ADR-002 invariant,
//! netcode.md: the command seam is testable without the server).

use hakurei_core::world::{
    CIRNO, Command, Coord, Event, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU, World, step,
};

/// Build a world with two combatants on a 10x10 grid.
fn two_entity_world() -> World {
    let mut w = World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    w
}

// ── Issue #2: World-sim seam ─────────────────────────────────────────────

#[test]
fn step_deterministic_same_input_same_output() {
    let cmd = Command::EndTurn;
    let (w1, e1) = step(two_entity_world(), cmd.clone());
    let (w2, e2) = step(two_entity_world(), cmd);
    assert_eq!(w1, w2, "same seed + command must yield identical state");
    assert_eq!(e1, e2, "same seed + command must yield identical events");
}

#[test]
fn illegal_command_returns_rejected_and_unchanged_state() {
    let original = two_entity_world();
    // Card index out of range.
    let cmd = Command::ApplySpellcard {
        caster: 0,
        card_index: 99,
        target: Coord::new(1, 1),
    };
    let (result, events) = step(original.clone(), cmd);
    assert_eq!(result, original, "illegal command must not change state");
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn nonexistent_entity_rejected() {
    let original = two_entity_world();
    let cmd = Command::Move {
        actor: 42,
        path: vec![Coord::new(1, 0)],
    };
    let (result, events) = step(original.clone(), cmd);
    assert_eq!(result, original);
    assert_eq!(events, vec![Event::Rejected]);
}

// ── Issue #3: Turn engine AP/MP economy ──────────────────────────────────

#[test]
fn move_costs_mp_equal_to_path_length() {
    let world = two_entity_world();
    let initial_mp = world.entities.get(&0).unwrap().mp;
    let cmd = Command::Move {
        actor: 0,
        path: vec![Coord::new(1, 0), Coord::new(2, 0)],
    };
    let (result, events) = step(world, cmd);
    let final_mp = result.entities.get(&0).unwrap().mp;
    assert_eq!(final_mp, initial_mp - 2, "2-step move costs 2 MP");
    assert!(events.iter().any(|e| matches!(e, Event::Moved { .. })));
    assert!(events.contains(&Event::Stepped));
}

#[test]
fn move_rejected_when_insufficient_mp() {
    let mut world = two_entity_world();
    // Drain MP to 1.
    world.entities.get_mut(&0).unwrap().mp = 1;
    let cmd = Command::Move {
        actor: 0,
        path: vec![Coord::new(1, 0), Coord::new(2, 0)],
    };
    let (result, events) = step(world.clone(), cmd);
    assert_eq!(result, world, "insufficient MP leaves state unchanged");
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn spellcard_costs_ap_and_reduces_ap() {
    let world = two_entity_world();
    let initial_ap = world.entities.get(&0).unwrap().ap;
    // Dream Seal: AP cost 3, range 4.
    let cmd = Command::ApplySpellcard {
        caster: 0,
        card_index: 0,
        target: Coord::new(2, 2),
    };
    let (result, events) = step(world, cmd);
    let final_ap = result.entities.get(&0).unwrap().ap;
    assert_eq!(final_ap, initial_ap - 3, "Dream Seal costs 3 AP");
    assert!(events.contains(&Event::Stepped));
}

#[test]
fn spellcard_rejected_when_insufficient_ap() {
    let mut world = two_entity_world();
    world.entities.get_mut(&0).unwrap().ap = 2;
    // Dream Seal costs 3 AP.
    let cmd = Command::ApplySpellcard {
        caster: 0,
        card_index: 0,
        target: Coord::new(2, 2),
    };
    let (result, events) = step(world.clone(), cmd);
    assert_eq!(result, world);
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn end_turn_advances_active_entity_and_resets_budgets() {
    let world = two_entity_world();
    // Entity 0 is active; EndTurn should advance to entity 1.
    let (result, events) = step(world, Command::EndTurn);
    assert_eq!(result.active_entity, 1);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::TurnEnded { next_entity: 1 }))
    );
    // Entity 1's budget should be reset to full — kit_for_tier(3) AP,
    // which carries the #296 tier-3 growth (+1) over the class base.
    let e1 = result.entities.get(&1).unwrap();
    let (ap, mp) = hakurei_core::world::sim::kit_for_tier(CIRNO, 3).budgets;
    assert_eq!(e1.ap, ap);
    assert_eq!(e1.mp, mp);
}

#[test]
fn command_from_non_active_entity_rejected() {
    let world = two_entity_world();
    // Entity 0 is active; entity 1 tries to act.
    let cmd = Command::Move {
        actor: 1,
        path: vec![Coord::new(5, 6)],
    };
    let (result, events) = step(world.clone(), cmd);
    assert_eq!(result, world);
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn determinism_after_sequence_of_legal_commands() {
    // Run the same sequence twice; states must be identical.
    fn run_sequence() -> World {
        let mut world = two_entity_world();
        let (w, _) = step(
            world,
            Command::Move {
                actor: 0,
                path: vec![Coord::new(1, 0)],
            },
        );
        world = w;
        let (w, _) = step(world, Command::EndTurn);
        world = w;
        let (w, _) = step(
            world,
            Command::Move {
                actor: 1,
                path: vec![Coord::new(5, 6)],
            },
        );
        w
    }
    assert_eq!(run_sequence(), run_sequence());
}
