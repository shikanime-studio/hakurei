//! Difficulty at the pacing players meet: they act until they are done, and the
//! server plays each enemy with `ai::play_turn`. The other balance gates give
//! both sides a single action per turn, which says little about real battles.

use hakurei_content::scenarios::{all_scenarios, find_scenario};
use hakurei_content::tier_scaling::apply_enemy_tier_scaling;
use hakurei_core::progression::{
    enemy_tier_for_level, kit_tier_for_level, milestone_budget_bonus, resolve_declared_kit,
    tier_card_cap,
};
use hakurei_core::world::character::{
    ClassId, SpellEffect, is_player_faction, spellcards_for_class,
};
use hakurei_core::world::grid::{Coord, chebyshev, pathfind, reachable_cells};
use hakurei_core::world::sim::kit_for_tier;
use hakurei_core::world::types::{Entity, EntityId, KitSpec};
use hakurei_core::world::{Command, Event, MARISA, REIMU, World, ai, step};

/// Whether the party reacts to the cells that declared cards mark.
#[derive(Clone, Copy, PartialEq)]
enum Party {
    Dodges,
    IgnoresMarks,
}

/// HP the party has left out of 200, or `None` after a loss.
fn play(scenario: &str, level: u32) -> Option<u32> {
    let kits = [REIMU, MARISA].map(|class| kit_for_tier(class, kit_tier_for_level(level)));
    play_with(scenario, level, kits, Party::Dodges)
}

fn play_with(scenario: &str, level: u32, kits: [KitSpec; 2], party: Party) -> Option<u32> {
    let mut w = find_scenario(scenario).build().unwrap();
    apply_enemy_tier_scaling(&mut w, enemy_tier_for_level(level), scenario);
    let (ap, mp) = milestone_budget_bonus(level);
    for (id, mut kit) in (0..).zip(kits) {
        kit.budgets = (kit.budgets.0 + ap, kit.budgets.1 + mp);
        w.equip(id, kit);
    }
    for _ in 0..500 {
        if w.is_over() {
            break;
        }
        w = if is_player_faction(w.entities[&w.active_entity].faction) {
            play_all(w, party)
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

/// A strong player's turn: always the cast that gets the most out of its AP,
/// from the best cell in reach, until nothing is left to cast.
fn play_all(mut w: World, party: Party) -> World {
    let actor = w.active_entity;
    while !w.is_over() && w.active_entity == actor {
        let command = best_cast(&w, actor)
            .map(|(_, cast)| cast)
            .or_else(|| move_to_cast(&w, actor));
        let Some(command) = command else { break };
        let (next, events) = step(w.clone(), command);
        if events == [Event::Rejected] {
            break;
        }
        w = next;
    }
    if w.is_over() || w.active_entity != actor {
        return w;
    }
    if party == Party::Dodges {
        let dodge = ai::avoid_declared(&w, actor, Command::EndTurn);
        if dodge != Command::EndTurn {
            w = step(w, dodge).0;
        }
    }
    step(w, Command::EndTurn).0
}

/// The attack that removes the most enemy HP per AP without hitting an ally.
fn best_cast(w: &World, actor: EntityId) -> Option<(u32, Command)> {
    let me = &w.entities[&actor];
    let bounds = (w.width, w.height);
    let mut best: Option<(u32, Command)> = None;
    for card_index in 0..me.spellcard_set.len() as u32 {
        let Some(card) = w.ready_card(actor, card_index) else {
            continue;
        };
        let SpellEffect::Damage(damage) = card.effect else {
            continue;
        };
        for foe in w.entities.values() {
            if !foe.alive || is_player_faction(foe.faction) {
                continue;
            }
            if chebyshev(me.pos, foe.pos) > card.range {
                continue;
            }
            let cells = card.aoe.cells(me.pos, foe.pos, bounds);
            let hit = |e: &&Entity| e.alive && e.id != actor && cells.contains(&e.pos);
            let hits = w.entities.values().filter(hit);
            if hits.clone().any(|e| is_player_faction(e.faction)) {
                continue;
            }
            // A kill also ends the turns of whoever dies, so count it as 40 HP
            // more, and let the weakest foe break ties.
            let value = |e: &Entity| {
                let kill = if damage >= e.hp { 40 } else { 0 };
                (damage.min(e.hp) + kill) * 1000 + 300_u32.saturating_sub(e.hp)
            };
            let score = hits.map(value).sum::<u32>() / card.ap_cost;
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                let cast = Command::ApplySpellcard {
                    caster: actor,
                    card_index,
                    target: foe.pos,
                };
                best = Some((score, cast));
            }
        }
    }
    best
}

/// A move to the cell with the best cast, or toward the enemy if there is none.
fn move_to_cast(w: &World, actor: EntityId) -> Option<Command> {
    let me = &w.entities[&actor];
    let cheapest = me.spellcard_set.iter().map(|c| c.ap_cost).min()?;
    if me.ap < cheapest {
        return None;
    }
    let occupied = |c: Coord| w.occupied_by_other(c, actor);
    let bounds = (w.width, w.height);
    let to = reachable_cells(me.pos, me.mp, occupied, bounds)
        .into_iter()
        .filter(|c| *c != me.pos)
        .max_by_key(|&cell| {
            let mut there = w.clone();
            there.entities.get_mut(&actor).unwrap().pos = cell;
            let score = best_cast(&there, actor).map(|(score, _)| score);
            let foes = w
                .entities
                .values()
                .filter(|e| e.alive && !is_player_faction(e.faction));
            let distance = foes.map(|e| chebyshev(cell, e.pos) as i64).min();
            let distance = distance.unwrap_or(0);
            (score, if score.is_some() { distance } else { -distance })
        })?;
    let path = pathfind(me.pos, to, me.mp, occupied, bounds)?;
    Some(Command::Move { actor, path })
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
        mansion(7) < mansion(1),
        "the mansion must get harder as the party levels: {} then {}",
        mansion(1),
        mansion(7)
    );
}

/// Every deck a player of `level` can declare that has a card to attack with
/// right away.
fn decks(class: ClassId, level: u32) -> Vec<KitSpec> {
    let tier = kit_tier_for_level(level);
    let table = spellcards_for_class(class);
    (0u32..1 << table.len())
        .filter(|picks| picks.count_ones() as usize == tier_card_cap(class, tier))
        .map(|picks| {
            let names: Vec<String> = (0..)
                .zip(&table)
                .filter(|(i, _)| picks >> i & 1 == 1)
                .map(|(_, card)| card.name.to_string())
                .collect();
            resolve_declared_kit(class, tier, &names).unwrap()
        })
        .filter(|kit| {
            kit.spellcards
                .iter()
                .any(|c| matches!(c.effect, SpellEffect::Damage(_)) && !c.declared)
        })
        .collect()
}

#[test]
fn reacting_to_declared_cards_decides_boss_fights() {
    let bosses = ["bamboo_forest", "scarlet_devil_mansion"];
    let wins = |party| {
        let (mut won, mut fights) = (0, 0);
        for (scenario, level) in bosses.iter().flat_map(|s| [5, 7, 9].map(|l| (s, l))) {
            for reimu in decks(REIMU, level) {
                for marisa in decks(MARISA, level) {
                    let kits = [reimu.clone(), marisa];
                    won += u32::from(play_with(scenario, level, kits, party).is_some());
                    fights += 1;
                }
            }
        }
        won * 100 / fights
    };
    let (dodging, ignoring) = (wins(Party::Dodges), wins(Party::IgnoresMarks));
    eprintln!("boss fights won: {dodging}% dodging, {ignoring}% ignoring the marks");
    assert!(dodging >= ignoring + 10);
    assert!(dodging < 100, "strong decks must still be able to lose");
}

/// The deck every player starts with won each of these fights by attacking
/// alone, before bosses had counters.
#[test]
fn the_default_deck_has_to_answer_the_boss() {
    let kits = |level| [REIMU, MARISA].map(|class| kit_for_tier(class, kit_tier_for_level(level)));
    let bosses = [
        "bamboo_forest",
        "scarlet_devil_mansion",
        "netherworld_steps",
        "netherworld_boss",
    ];
    for scenario in bosses {
        let hp_left = |party| -> u32 {
            [5, 7, 9]
                .iter()
                .filter_map(|&level| play_with(scenario, level, kits(level), party))
                .sum()
        };
        let (dodging, ignoring) = (hp_left(Party::Dodges), hp_left(Party::IgnoresMarks));
        eprintln!("{scenario}: {dodging} HP left of 600 dodging, {ignoring} ignoring the marks");
        assert!(dodging > ignoring, "{scenario} must reward dodging");
    }
}

/// A player who takes one action per turn never hurts a boss enough for a
/// counter, so counters change nothing for beginners.
#[test]
fn one_action_per_turn_sets_off_no_counter() {
    for s in all_scenarios() {
        for level in 1..=9 {
            let mut w = s.build().unwrap();
            apply_enemy_tier_scaling(&mut w, enemy_tier_for_level(level), s.name);
            let (ap, mp) = milestone_budget_bonus(level);
            for (id, class) in (0..).zip([REIMU, MARISA]) {
                let mut kit = kit_for_tier(class, kit_tier_for_level(level));
                kit.budgets = (kit.budgets.0 + ap, kit.budgets.1 + mp);
                w.equip(id, kit);
            }
            for _ in 0..500 {
                if w.is_over() {
                    break;
                }
                let actor = w.active_entity;
                w = if is_player_faction(w.entities[&actor].faction) {
                    let command = ai::decide(&w, actor);
                    let w = step(w, command).0;
                    assert!(
                        w.declared.iter().all(|d| d.guard.is_some()),
                        "{} at level {level}",
                        s.name
                    );
                    if w.is_over() {
                        w
                    } else {
                        step(w, Command::EndTurn).0
                    }
                } else {
                    ai::play_turn(w)
                };
            }
        }
    }
}
