//! A battle loaded from storage must continue exactly as the original would
//! have (ADR-004): saving loses nothing the simulation reads.

use hakurei_content::{attach_boss_phases, find_scenario};
use hakurei_core::world::grid::Coord;
use hakurei_core::world::types::{Command, Event, KitSpec, World};
use hakurei_core::world::{CIRNO, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU, ai, step};

fn reload(world: &World) -> World {
    serde_json::from_str(&serde_json::to_string(world).expect("save")).expect("load")
}

#[test]
fn battle_reloaded_at_every_step_ends_like_the_original() {
    for scenario in hakurei_content::all_scenarios() {
        let mut original = scenario.build().expect("scenario builds");
        attach_boss_phases(&mut original, 3);
        let mut reloaded = original.clone();
        let mut phases = 0;
        let mut streaks = 0;
        for _ in 0..600 {
            if original.is_over() {
                break;
            }
            reloaded = reload(&reloaded);
            // One action, then the turn ends: the way the server plays.
            let actor = original.active_entity;
            for command in [ai::decide(&original, actor), Command::EndTurn] {
                assert!(
                    command == Command::EndTurn || command == ai::decide(&reloaded, actor),
                    "{}: the reloaded battle chose another action",
                    scenario.name
                );
                let (next, events) = step(original, command.clone());
                original = next;
                reloaded = step(reloaded, command).0;
                phases += events
                    .iter()
                    .filter(|e| matches!(e, Event::PhaseChanged { .. }))
                    .count();
                streaks += original.cast_streaks.len();
                assert_eq!(original, reloaded, "{}: state diverged", scenario.name);
            }
        }
        assert!(original.is_over(), "{} must resolve", scenario.name);
        assert!(
            streaks > 0,
            "{} never exercised cast streaks",
            scenario.name
        );
        if find_scenario("scarlet_devil_mansion").name == scenario.name {
            assert!(phases > 0, "the boss never changed phase");
        }
    }
}

fn duel() -> World {
    let mut w = World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    w
}

#[test]
fn rejected_move_keeps_the_cast_streak() {
    let mut w = duel();
    w.cast_streaks.insert(0, (Coord::new(0, 0), 2));
    let before = w.clone();
    let blocked = Command::Move {
        actor: 0,
        path: vec![Coord::new(9, 9)],
    };
    let (after, events) = step(w, blocked);
    assert_eq!(events, vec![Event::Rejected]);
    assert_eq!(after, before, "a rejected command must change nothing");
}

#[test]
fn commands_after_a_draw_change_nothing() {
    let mut w = duel();
    for e in w.entities.values_mut() {
        e.alive = false;
        e.hp = 0;
    }
    w.mutual_elimination = true;
    let before = w.clone();
    let (after, events) = step(w, Command::EndTurn);
    assert_eq!(events, vec![Event::Rejected]);
    assert_eq!(after, before);
}

#[test]
fn equip_keeps_the_turn_order() {
    let mut w = duel();
    let kit = KitSpec {
        spellcards: Vec::new(),
        budgets: (9, 8),
    };
    w.equip(0, kit);
    assert_eq!(w.turn_order, vec![0, 1]);
    assert_eq!((w.entities[&0].ap, w.entities[&0].mp), (9, 8));
    assert_eq!(w.entities[&0].budget, Some((9, 8)));
}
