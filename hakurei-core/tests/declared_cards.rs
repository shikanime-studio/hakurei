//! Declared spellcards, graze, cooldowns and beams.

use hakurei_core::world::grid::{AoeShape, aoe_cells};
use hakurei_core::world::sim::MAX_GRAZE;
use hakurei_core::world::types::{BossPhases, Counter};
use hakurei_core::world::{
    Command, Coord, EntityId, Event, FACTION_FOREST, FACTION_HAKUREI, FACTION_SDM, MARISA, REIMU,
    REMILIA, SpellEffect, Spellcard, World, ai, step,
};

const HERO: EntityId = 0;
const BOSS: EntityId = 1;

fn card(aoe: AoeShape, effect: SpellEffect) -> Spellcard {
    Spellcard {
        name: "Test Sign".into(),
        ap_cost: 3,
        range: 8,
        aoe,
        effect,
        cooldown: 0,
        declared: false,
    }
}

fn declared(aoe: AoeShape, damage: u32) -> Spellcard {
    Spellcard {
        declared: true,
        ..card(aoe, SpellEffect::Damage(damage))
    }
}

/// The boss acts first, with `boss_card`; the hero stands 4 cells away and
/// holds a 10-damage card.
fn duel(boss_card: Spellcard) -> World {
    let mut w = World::new(12, 12);
    w.spawn_entity(HERO, REIMU, FACTION_HAKUREI, Coord::new(5, 5));
    w.spawn_entity(BOSS, REMILIA, FACTION_SDM, Coord::new(5, 9));
    w.active_entity = BOSS;
    w.entities.get_mut(&BOSS).unwrap().spellcard_set = vec![boss_card];
    w.entities.get_mut(&HERO).unwrap().spellcard_set =
        vec![card(AoeShape::Single, SpellEffect::Damage(10))];
    w
}

fn cast(w: World, caster: EntityId, target: Coord) -> (World, Vec<Event>) {
    step(
        w,
        Command::ApplySpellcard {
            caster,
            card_index: 0,
            target,
        },
    )
}

fn end_turn(w: World) -> (World, Vec<Event>) {
    step(w, Command::EndTurn)
}

fn walk(w: World, actor: EntityId, path: Vec<Coord>) -> World {
    let (w, events) = step(w, Command::Move { actor, path });
    assert_ne!(events, vec![Event::Rejected]);
    w
}

/// The boss declares a 3x3 card on the hero, whose turn it then is.
fn declared_on_hero() -> World {
    let w = duel(declared(AoeShape::Radius(1), 20));
    let (w, events) = cast(w, BOSS, Coord::new(5, 5));
    assert!(events.contains(&Event::CardDeclared {
        caster: BOSS,
        card: 0
    }));
    assert_eq!(w.entities[&HERO].hp, 100, "declaring hurts nobody yet");
    end_turn(w).0
}

#[test]
fn declared_card_hits_whoever_stays() {
    let (w, events) = end_turn(declared_on_hero());
    assert!(events.contains(&Event::CardUnleashed { caster: BOSS }));
    assert_eq!(w.entities[&HERO].hp, 80);
    assert!(w.declared.is_empty(), "it goes off once");
}

#[test]
fn stepping_just_outside_grazes_and_pays_ap() {
    let w = walk(
        declared_on_hero(),
        HERO,
        vec![Coord::new(4, 5), Coord::new(3, 5)],
    );
    let (w, events) = end_turn(w);
    assert_eq!(w.entities[&HERO].hp, 100);
    assert!(events.contains(&Event::Grazed { entity: HERO }));
    let budget = w.entities[&HERO].budget.unwrap().0;
    let (w, _) = end_turn(w);
    assert_eq!(w.entities[&HERO].ap, budget + 1);
    assert_eq!(w.entities[&HERO].graze, 0, "graze is spent");
}

#[test]
fn running_far_away_earns_no_graze() {
    let w = walk(
        declared_on_hero(),
        HERO,
        vec![Coord::new(4, 5), Coord::new(3, 5), Coord::new(2, 5)],
    );
    let (w, _) = end_turn(w);
    assert_eq!(w.entities[&HERO].hp, 100);
    assert_eq!(w.entities[&HERO].graze, 0);
}

#[test]
fn graze_is_capped() {
    let mut w = duel(card(AoeShape::Single, SpellEffect::Damage(1)));
    w.entities.get_mut(&BOSS).unwrap().ap = 100;
    for _ in 0..MAX_GRAZE + 2 {
        w = cast(w, BOSS, Coord::new(5, 6)).0;
    }
    assert_eq!(w.entities[&HERO].graze, MAX_GRAZE);
}

#[test]
fn enough_damage_breaks_a_declared_card() {
    // 15% of the boss's 100 HP: the first 10-damage hit is not enough.
    let (w, events) = cast(declared_on_hero(), HERO, Coord::new(5, 9));
    assert!(!events.contains(&Event::CardBroken { caster: BOSS }));
    let (w, events) = cast(w, HERO, Coord::new(5, 9));
    assert!(events.contains(&Event::CardBroken { caster: BOSS }));
    let (w, _) = end_turn(w);
    assert_eq!(w.entities[&HERO].hp, 100, "a broken card never goes off");
}

#[test]
fn freezing_the_caster_breaks_its_card() {
    let mut w = declared_on_hero();
    w.entities.get_mut(&HERO).unwrap().spellcard_set =
        vec![card(AoeShape::Single, SpellEffect::Freeze)];
    let (_, events) = cast(w, HERO, Coord::new(5, 9));
    assert!(events.contains(&Event::CardBroken { caster: BOSS }));
}

/// The hero's turn, against a boss who answers 20 damage in one round.
fn against_a_counter() -> World {
    let mut w = duel(card(AoeShape::Single, SpellEffect::Damage(1)));
    w.entities.get_mut(&BOSS).unwrap().counter = Some(Counter {
        card: Spellcard {
            range: 0,
            ..declared(AoeShape::Radius(1), 30)
        },
        hp: 20,
    });
    end_turn(w).0
}

#[test]
fn heavy_damage_in_one_round_sets_off_a_counter() {
    let boss = Coord::new(5, 9);
    let (w, events) = cast(against_a_counter(), HERO, boss);
    assert!(!events.contains(&Event::CounterDeclared { caster: BOSS }));
    assert_eq!(w.entities[&BOSS].counter_in(), Some(10));
    let (mut w, events) = cast(w, HERO, boss);
    assert!(events.contains(&Event::CounterDeclared { caster: BOSS }));
    assert_eq!(w.entities[&BOSS].counter_in(), None);
    assert!(w.is_threatened(HERO, Coord::new(5, 5)), "aimed at the hero");

    // Neither more damage nor a second trigger changes it.
    w.entities.get_mut(&HERO).unwrap().ap = 30;
    for _ in 0..3 {
        w = cast(w, HERO, boss).0;
    }
    assert_eq!(w.declared.len(), 1);
    let (w, events) = end_turn(w);
    assert!(events.contains(&Event::CardUnleashed { caster: BOSS }));
    assert_eq!(w.entities[&HERO].hp, 70);
    assert_eq!(w.entities[&BOSS].counter_in(), Some(20), "a new round");
}

#[test]
fn damage_spread_over_rounds_sets_off_no_counter() {
    let mut w = against_a_counter();
    for _ in 0..4 {
        let (next, events) = cast(w, HERO, Coord::new(5, 9));
        assert!(!events.contains(&Event::CounterDeclared { caster: BOSS }));
        w = end_turn(end_turn(next).0).0;
    }
    assert_eq!(w.entities[&BOSS].hp, 60);
}

#[test]
fn a_counter_replaces_a_declared_card_and_outlives_a_phase() {
    let mut w = against_a_counter();
    w.boss_phases.insert(
        BOSS,
        BossPhases {
            hp_thresholds: vec![90, 80],
            cards: vec![w.entities[&BOSS].spellcard_set.clone(); 2],
            fired: 0,
        },
    );
    // The first hit starts a phase, so only then does she hold a card.
    w = cast(w, HERO, Coord::new(5, 9)).0;
    let mut waiting = declared_on_hero().declared;
    waiting[0].guard = Some(50);
    w.declared = waiting;
    w.boss_phases.get_mut(&BOSS).unwrap().hp_thresholds[1] = 70;
    let (w, events) = cast(w, HERO, Coord::new(5, 9));
    assert!(events.contains(&Event::CardBroken { caster: BOSS }));
    assert_eq!(w.declared.len(), 1);
    assert_eq!(w.declared[0].guard, None);

    let mut w = w;
    w.entities.get_mut(&HERO).unwrap().ap = 10;
    let (w, events) = cast(w, HERO, Coord::new(5, 9));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::PhaseChanged { .. }))
    );
    assert_eq!(w.declared.len(), 1, "a new phase does not break it");
}

#[test]
fn freezing_the_caster_breaks_its_counter() {
    let w = cast(against_a_counter(), HERO, Coord::new(5, 9)).0;
    let mut w = cast(w, HERO, Coord::new(5, 9)).0;
    let hero = w.entities.get_mut(&HERO).unwrap();
    hero.ap = 10;
    hero.spellcard_set = vec![card(AoeShape::Single, SpellEffect::Freeze)];
    let (w, events) = cast(w, HERO, Coord::new(5, 9));
    assert!(events.contains(&Event::CardBroken { caster: BOSS }));
    assert!(w.declared.is_empty());
}

/// Reimu and Marisa belong to two factions but fight on one side.
#[test]
fn control_cards_spare_the_allied_faction() {
    let mut w = declared_on_hero();
    w.spawn_entity(2, MARISA, FACTION_FOREST, Coord::new(6, 9));
    w.entities.get_mut(&HERO).unwrap().spellcard_set =
        vec![card(AoeShape::Radius(1), SpellEffect::Freeze)];
    let (w, _) = cast(w, HERO, Coord::new(5, 9));
    assert!(w.entities[&BOSS].is_frozen());
    assert!(!w.entities[&2].is_frozen());
}

#[test]
fn a_new_boss_phase_breaks_the_old_phases_card() {
    let mut w = declared_on_hero();
    w.boss_phases.insert(
        BOSS,
        BossPhases {
            hp_thresholds: vec![95],
            cards: vec![vec![card(AoeShape::Single, SpellEffect::Damage(1))]],
            fired: 0,
        },
    );
    let (w, events) = cast(w, HERO, Coord::new(5, 9));
    assert!(events.contains(&Event::CardBroken { caster: BOSS }));
    assert!(w.declared.is_empty());
}

#[test]
fn a_declared_kill_ends_the_battle() {
    let mut w = declared_on_hero();
    w.entities.get_mut(&HERO).unwrap().hp = 20;
    let (w, events) = end_turn(w);
    assert_eq!(w.winner, Some(FACTION_SDM));
    assert!(events.contains(&Event::Died { entity: HERO }));
}

#[test]
fn only_one_card_can_be_declared_at_a_time() {
    let w = duel(declared(AoeShape::Radius(1), 20));
    let (w, _) = cast(w, BOSS, Coord::new(5, 5));
    assert!(w.entities[&BOSS].ap >= 3);
    let (_, events) = cast(w, BOSS, Coord::new(5, 5));
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn a_resting_card_is_rejected_until_its_cooldown_ends() {
    let mut w = duel(Spellcard {
        cooldown: 2,
        ..card(AoeShape::Single, SpellEffect::Damage(1))
    });
    let target = Coord::new(5, 5);
    w = cast(w, BOSS, target).0;
    assert_eq!(cast(w.clone(), BOSS, target).1, vec![Event::Rejected]);
    // One own turn later it still rests, two own turns later it is ready.
    w = end_turn(end_turn(w).0).0;
    assert_eq!(cast(w.clone(), BOSS, target).1, vec![Event::Rejected]);
    w = end_turn(end_turn(w).0).0;
    assert_ne!(cast(w, BOSS, target).1, vec![Event::Rejected]);
}

#[test]
fn the_ai_walks_out_of_a_declared_card_and_grazes_it() {
    let mut w = declared_on_hero();
    w.entities.get_mut(&HERO).unwrap().ap = 0;
    // Walking towards the boss already leaves the blast.
    let (approached, _) = step(w.clone(), ai::decide(&w, HERO));
    assert!(!approached.is_threatened(HERO, approached.entities[&HERO].pos));
    // With nothing better to do, it takes the shortest way out.
    let command = ai::avoid_declared(&w, HERO, Command::EndTurn);
    assert!(matches!(command, Command::Move { .. }), "{command:?}");
    let (w, _) = step(w, command);
    let (w, _) = end_turn(w);
    assert_eq!(w.entities[&HERO].hp, 100);
    assert_eq!(w.entities[&HERO].graze, 1);
}

#[test]
fn beam_runs_through_the_target_at_any_angle() {
    let from = Coord::new(5, 5);
    let beam = |x, y| aoe_cells(from, Coord::new(x, y), AoeShape::Beam(4), (12, 12));
    let cells = |c: &[(i32, i32)]| c.iter().map(|&(x, y)| Coord::new(x, y)).collect::<Vec<_>>();
    assert_eq!(beam(7, 5), cells(&[(6, 5), (7, 5), (8, 5), (9, 5)]));
    assert_eq!(beam(3, 3), cells(&[(4, 4), (3, 3), (2, 2), (1, 1)]));
    assert!(beam(8, 6).contains(&Coord::new(8, 6)));
    let mirrored: Vec<Coord> = beam(8, 6)
        .iter()
        .map(|c| Coord::new(10 - c.x, c.y))
        .collect();
    assert_eq!(beam(2, 6), mirrored);
    assert!(beam(5, 5).is_empty(), "a beam needs a direction");
}

#[test]
fn battles_saved_before_these_rules_still_load() {
    let mut saved =
        serde_json::to_value(duel(card(AoeShape::Single, SpellEffect::Freeze))).unwrap();
    saved.as_object_mut().unwrap().remove("declared");
    let entity = saved["entities"]["0"].as_object_mut().unwrap();
    entity.remove("cooldowns");
    entity.remove("graze");
    assert!(serde_json::from_value::<World>(saved).is_ok());
}
