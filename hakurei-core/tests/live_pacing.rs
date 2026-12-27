//! Difficulty at the pacing players meet: they act until they are done, and the
//! server plays each enemy with `ai::play_turn`. The other balance gates give
//! both sides a single action per turn, which says little about real battles.

use hakurei_content::scenarios::{all_scenarios, find_scenario};
use hakurei_content::tier_scaling::apply_enemy_tier_scaling;
use hakurei_core::progression::{enemy_tier_for_level, kit_tier_for_level};
use hakurei_core::world::character::is_player_faction;
use hakurei_core::world::sim::kit_for_tier;
use hakurei_core::world::{Command, World, ai, step};

/// HP the party has left out of 200, or `None` after a loss.
fn play(scenario: &str, level: u32) -> Option<u32> {
    let mut w = find_scenario(scenario).build().unwrap();
    apply_enemy_tier_scaling(&mut w, enemy_tier_for_level(level), scenario);
    for id in [0, 1] {
        let kit = kit_for_tier(w.entities[&id].class, kit_tier_for_level(level));
        w.equip(id, kit);
    }
    for _ in 0..500 {
        if w.is_over() {
            break;
        }
        w = if is_player_faction(w.entities[&w.active_entity].faction) {
            play_all(w)
        } else {
            ai::play_turn(w)
        };
    }
    assert!(w.is_over(), "{scenario} at level {level} never ends");
    w.winner.filter(|f| is_player_faction(*f)).map(|_| {
        w.entities
            .values()
            .filter(|e| is_player_faction(e.faction))
            .map(|e| e.hp)
            .sum()
    })
}

/// A player who spends everything, one sensible action at a time, and stays
/// back once nothing is left to cast.
fn play_all(mut w: World) -> World {
    let actor = w.active_entity;
    for _ in 0..20 {
        let cards = w.entities[&actor].spellcard_set.len() as u32;
        let can_cast = (0..cards).any(|i| w.ready_card(actor, i).is_some());
        let command = if can_cast {
            ai::decide(&w, actor)
        } else {
            ai::avoid_declared(&w, actor, Command::EndTurn)
        };
        if command == Command::EndTurn || w.is_over() {
            break;
        }
        w = step(w, command).0;
    }
    step(w, Command::EndTurn).0
}

#[test]
fn fights_start_winnable_and_bosses_become_a_threat() {
    for level in [1, 3, 7] {
        for s in all_scenarios() {
            let left = play(s.name, level);
            eprintln!("L{level} {:>22}: {left:?}", s.name);
        }
    }
    for s in all_scenarios() {
        assert!(play(s.name, 1).is_some(), "{} is lost at level 1", s.name);
    }
    let mansion = |level| play("scarlet_devil_mansion", level).unwrap_or(0);
    assert!(
        mansion(7) < mansion(1) / 2,
        "the mansion must get harder as the party levels: {} then {}",
        mansion(1),
        mansion(7)
    );
}
