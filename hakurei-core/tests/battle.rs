//! Battle-completeness tests: occupancy, death, frozen mechanics, win/lose,
//! turn-start budgets, and the deterministic enemy AI (issues #3, #4, #5).
//!
//! All in-process against the pure `step` seam — no server required.

use hakurei_core::world::{
    CIRNO, Command, Coord, Event, FACTION_HAKUREI, FACTION_MOUNTAIN, MARISA, REIMU, StatusKind,
    World, ai, step,
};

fn skirmish() -> World {
    let mut w = World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    w
}

// ── Occupancy (#4) ───────────────────────────────────────────────────────

#[test]
fn move_into_occupied_cell_rejected() {
    let world = skirmish();
    // Reimu (0) at (0,0), Cirno (1) at (5,5). Place a blocker at (1,0).
    let original = {
        let mut w = world.clone();
        w.spawn_entity(9, REIMU, FACTION_HAKUREI, Coord::new(1, 0));
        w
    };
    let cmd = Command::Move {
        actor: 0,
        path: vec![Coord::new(1, 0)],
    };
    let (result, events) = step(original.clone(), cmd);
    assert_eq!(result, original, "blocked move leaves state unchanged");
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn move_path_through_occupied_cell_rejected() {
    let world = skirmish();
    let original = {
        let mut w = world.clone();
        w.spawn_entity(9, CIRNO, FACTION_MOUNTAIN, Coord::new(1, 0));
        w
    };
    // Path (1,0)->(2,0) walks through the blocker at (1,0).
    let cmd = Command::Move {
        actor: 0,
        path: vec![Coord::new(1, 0), Coord::new(2, 0)],
    };
    let (result, events) = step(original.clone(), cmd);
    assert_eq!(result, original);
    assert_eq!(events, vec![Event::Rejected]);
}

// ── Death + turn skipping ────────────────────────────────────────────────

#[test]
fn lethal_damage_emits_died_and_dead_entity_is_skipped() {
    let mut world = World::new(10, 10);
    // Reimu at (0,0) with a 100-damage card; Cirno at (5,5).
    world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    world.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    // Give Reimu a 1-AP, range-9, single-target 100-damage card.
    world
        .entities
        .get_mut(&0)
        .unwrap()
        .spellcard_set
        .push(hakurei_core::world::Spellcard {
            name: "Test Nuke",
            ap_cost: 1,
            range: 9,
            aoe: hakurei_core::world::AoeShape::Single,
            effect: hakurei_core::world::SpellEffect::Damage(100),
        });

    let (world, events) = step(
        world,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 3,
            target: Coord::new(5, 5),
        },
    );
    assert!(!world.entities[&1].alive, "Cirno must be dead");
    assert!(events.contains(&Event::Died { entity: 1 }));
    assert_eq!(world.winner, Some(FACTION_HAKUREI));
    assert!(events.contains(&Event::BattleEnded {
        winner: FACTION_HAKUREI
    }));

    // Further commands are rejected after the battle is decided.
    let (world2, events2) = step(world.clone(), Command::EndTurn);
    assert_eq!(world2, world);
    assert_eq!(events2, vec![Event::Rejected]);
}

#[test]
fn end_turn_skips_dead_entities() {
    let mut world = World::new(10, 10);
    world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    world.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    world.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(6, 6));
    // Entity 1 dies before its turn.
    world.entities.get_mut(&1).unwrap().alive = false;
    world.entities.get_mut(&1).unwrap().hp = 0;

    let (world, events) = step(world, Command::EndTurn);
    // Active jumps 0 → 2, skipping dead 1.
    assert_eq!(world.active_entity, 2);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::TurnStarted {
            entity: 2,
            ap: _,
            mp: _
        }
    )));
}

// ── Frozen mechanics (#5) ────────────────────────────────────────────────

#[test]
fn frozen_entity_loses_next_turn_and_status_expires() {
    let world = skirmish();
    // Reimu (0) casts Perfect Freeze-equivalent: apply Frozen to Cirno (1).
    let world = {
        let mut w = world.clone();
        w.entities
            .get_mut(&1)
            .unwrap()
            .statuses
            .push(StatusKind::Frozen);
        w
    };
    // End Reimu's turn → Cirno's turn starts frozen: AP/MP zeroed, status
    // removed, StatusEnded emitted.
    let (world, events) = step(world, Command::EndTurn);
    assert_eq!(world.active_entity, 1);
    assert_eq!(world.entities[&1].ap, 0);
    assert_eq!(world.entities[&1].mp, 0);
    assert!(!world.entities[&1].is_frozen());
    assert!(events.contains(&Event::StatusEnded {
        target: 1,
        status: StatusKind::Frozen
    }));
    assert!(events.iter().any(|e| matches!(
        e,
        Event::TurnStarted {
            entity: 1,
            ap: 0,
            mp: 0
        }
    )));

    // The frozen entity cannot move even if it had MP (it has none).
    let (_, events) = step(
        world,
        Command::Move {
            actor: 1,
            path: vec![Coord::new(5, 6)],
        },
    );
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn freeze_applies_status_and_is_idempotent() {
    let world = skirmish();
    // Cirno (1) is out of range of Reimu's cards; use a custom card.
    let mut world = world;
    world
        .entities
        .get_mut(&0)
        .unwrap()
        .spellcard_set
        .push(hakurei_core::world::Spellcard {
            name: "Test Freeze",
            ap_cost: 1,
            range: 9,
            aoe: hakurei_core::world::AoeShape::Single,
            effect: hakurei_core::world::SpellEffect::Freeze,
        });
    let (world, events) = step(
        world,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 3,
            target: Coord::new(5, 5),
        },
    );
    assert!(world.entities[&1].is_frozen());
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::StatusApplied { .. }))
            .count(),
        1,
        "freeze applies exactly once"
    );
}

// ── Turn-start budgets + event costs ─────────────────────────────────────

#[test]
fn turn_started_carries_fresh_budgets() {
    let world = skirmish();
    let (world, events) = step(world, Command::EndTurn);
    // #296: spawn_entity uses kit_for_tier(class, 3), whose AP budget now
    // carries the tier-3 growth (+1) on top of the class base.
    let (ap, mp) = hakurei_core::world::sim::kit_for_tier(CIRNO, 3).budgets;
    assert!(events.iter().any(|e| matches!(
        e,
        Event::TurnStarted {
            entity: 1,
            ap: e_ap,
            mp: e_mp
        } if *e_ap == ap && *e_mp == mp
    )));
    assert_eq!(world.entities[&1].ap, ap);
    assert_eq!(world.entities[&1].mp, mp);
}

#[test]
fn moved_event_carries_mp_cost() {
    let world = skirmish();
    let (_, events) = step(
        world,
        Command::Move {
            actor: 0,
            path: vec![Coord::new(1, 0), Coord::new(2, 0)],
        },
    );
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Moved {
            actor: 0,
            mp_cost: 2,
            ..
        }
    )));
}

#[test]
fn spellcast_event_carries_ap_cost() {
    let world = skirmish();
    let (_, events) = step(
        world,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 0, // Dream Seal: AP 3
            target: Coord::new(2, 2),
        },
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::SpellCast { ap_cost: 3, .. }))
    );
}

// ── Deterministic enemy AI ───────────────────────────────────────────────

#[test]
fn ai_casts_in_range_damage_card() {
    let world = skirmish();
    // Cirno (1) is active at (5,5); Reimu (0) at (0,0) — far. Give Cirno a
    // test damage card with long range, then swap active to Cirno.
    let world = {
        let mut w = world;
        w.entities
            .get_mut(&1)
            .unwrap()
            .spellcard_set
            .push(hakurei_core::world::Spellcard {
                name: "Test Spark",
                ap_cost: 2,
                range: 9,
                aoe: hakurei_core::world::AoeShape::Single,
                effect: hakurei_core::world::SpellEffect::Damage(20),
            });
        w.active_entity = 1;
        // Even posture phase (tick+actor): the #215 strafe cadence must not
        // hijack a cast-test scenario.
        w.tick = 1;
        w
    };
    match ai::decide(&world, 1) {
        Command::ApplySpellcard {
            caster: 1,
            card_index: 3,
            target,
        } => assert_eq!(target, Coord::new(0, 0), "AI targets the enemy"),
        other => panic!("expected spellcast, got {other:?}"),
    }
}

#[test]
fn ai_approaches_enemy_when_out_of_range() {
    let world = skirmish();
    // Cirno active at (7,9), Reimu at (0,0): distance 9 > her max card
    // range (5), so the AI must close the gap instead of casting.
    let world = {
        let mut w = world;
        w.entities.get_mut(&1).unwrap().pos = Coord::new(7, 9);
        w.active_entity = 1;
        // Even posture phase (tick+actor): the #215 strafe cadence must not
        // hijack a cast-test scenario.
        w.tick = 1;
        w
    };
    match ai::decide(&world, 1) {
        Command::Move { actor: 1, path } => {
            assert!(!path.is_empty(), "AI must move toward the enemy");
            // First step must be adjacent to (7,9) and closer to (0,0).
            let first = path[0];
            assert_eq!(hakurei_core::world::chebyshev(Coord::new(7, 9), first), 1);
            assert!(
                hakurei_core::world::chebyshev(first, Coord::new(0, 0))
                    < hakurei_core::world::chebyshev(Coord::new(7, 9), Coord::new(0, 0))
            );
        }
        other => panic!("expected move, got {other:?}"),
    }
}

#[test]
fn ai_ends_turn_when_no_enemies_left() {
    let world = skirmish();
    let world = {
        let mut w = world;
        w.entities.get_mut(&0).unwrap().alive = false;
        w.entities.get_mut(&0).unwrap().hp = 0;
        w.active_entity = 1;
        w
    };
    assert_eq!(ai::decide(&world, 1), Command::EndTurn);
}

#[test]
fn ai_respects_mp_budget_when_approaching() {
    let world = skirmish();
    let world = {
        let mut w = world;
        w.active_entity = 1;
        w.entities.get_mut(&1).unwrap().mp = 2; // Cirno budget is 7; cap it
        w
    };
    if let Command::Move { actor: 1, path } = ai::decide(&world, 1) {
        assert!(path.len() as u32 <= 2, "AI path must fit MP budget");
    }
}

// ── Remilia lifesteal (#37) ──────────────────────────────────────────────

#[test]
fn drain_damages_and_heals_caster() {
    let mut w = World::new(10, 10);
    w.spawn_entity(
        0,
        hakurei_core::world::REMILIA,
        FACTION_MOUNTAIN,
        Coord::new(0, 0),
    );
    w.spawn_entity(1, REIMU, FACTION_HAKUREI, Coord::new(2, 0));
    // Put the caster at half HP so the heal is observable.
    w.entities.get_mut(&0).unwrap().hp = 50;

    // Fate Steal (card 0): Drain(4), range 6, cost 3. Caster must be active.
    w.active_entity = 0;
    let (result, events) = step(
        w,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 0,
            target: Coord::new(2, 0),
        },
    );

    // Target took 4.
    assert_eq!(result.entities[&1].hp, 96, "drain deals its damage");
    // Caster healed by ceil(4/2) = 2 → 52 (lifesteal floor).
    assert_eq!(result.entities[&0].hp, 52, "caster heals half the damage");
    assert!(
        matches!(
            events.iter().find(|e| matches!(
                e,
                Event::Healed {
                    target: 0,
                    amount: 2
                }
            )),
            Some(_)
        ),
        "a Healed event records the lifesteal"
    );
}

#[test]
fn drain_heal_caps_at_max_hp() {
    let mut w = World::new(10, 10);
    w.spawn_entity(
        0,
        hakurei_core::world::REMILIA,
        FACTION_MOUNTAIN,
        Coord::new(0, 0),
    );
    w.spawn_entity(1, REIMU, FACTION_HAKUREI, Coord::new(1, 0));

    // Caster already at full HP: no heal event, hp stays capped.
    w.active_entity = 0;
    let (result, events) = step(
        w,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 0,
            target: Coord::new(1, 0),
        },
    );
    assert_eq!(result.entities[&0].hp, result.entities[&0].max_hp);
    assert!(
        !events.iter().any(|e| matches!(e, Event::Healed { .. })),
        "no Healed event when already full"
    );
}

#[test]
fn remilia_kit_is_registered() {
    let cards = hakurei_core::world::spellcards_for_class(hakurei_core::world::REMILIA);
    // #310 slice 2 added the Scarlet Mist glyph as the 4th card.
    assert_eq!(cards.len(), 4, "boss carries a four-card kit");
    assert!(
        cards
            .iter()
            .any(|c| matches!(c.effect, hakurei_core::world::SpellEffect::Drain(_))),
        "kit includes a lifesteal card"
    );
    assert!(
        cards
            .iter()
            .any(|c| matches!(c.effect, hakurei_core::world::SpellEffect::Glyph { .. })),
        "kit includes the zone-denial glyph"
    );
    let budget = hakurei_core::world::budget_for_class(hakurei_core::world::REMILIA);
    assert_eq!(budget, (8, 4), "boss-grade AP budget (post budget-bind)");
}
