//! Tactical grid + spellcard resolution tests (issue #4).
//!
//! Tests range computation (Chebyshev), AoE cell enumeration, in-range hits,
//! and out-of-range rejection using the `characters.md` §3 spellcard catalog.

use hakurei_core::world::{
    AoeShape, CIRNO, Command, Coord, Event, FACTION_HAKUREI, FACTION_MOUNTAIN, MARISA, REIMU,
    World, aoe_cells, chebyshev, in_bounds, manhattan, step,
};

// ── Grid math (#4) ───────────────────────────────────────────────────────

#[test]
fn chebyshev_distance_diagonal_is_one() {
    assert_eq!(chebyshev(Coord::new(0, 0), Coord::new(1, 1)), 1);
    assert_eq!(chebyshev(Coord::new(3, 3), Coord::new(5, 4)), 2);
    assert_eq!(chebyshev(Coord::new(0, 0), Coord::new(0, 0)), 0);
}

#[test]
fn manhattan_distance_no_diagonal_discount() {
    assert_eq!(manhattan(Coord::new(0, 0), Coord::new(1, 1)), 2);
    assert_eq!(manhattan(Coord::new(0, 0), Coord::new(3, 4)), 7);
}

#[test]
fn in_bounds_check() {
    assert!(in_bounds(Coord::new(0, 0), (10, 10)));
    assert!(in_bounds(Coord::new(9, 9), (10, 10)));
    assert!(!in_bounds(Coord::new(-1, 0), (10, 10)));
    assert!(!in_bounds(Coord::new(10, 0), (10, 10)));
}

// ── AoE shape enumeration (#4) ───────────────────────────────────────────

#[test]
fn aoe_single_hits_one_cell() {
    let cells = aoe_cells(
        Coord::new(5, 5),
        Coord::new(5, 5),
        AoeShape::Single,
        (10, 10),
    );
    assert_eq!(cells, vec![Coord::new(5, 5)]);
}

#[test]
fn aoe_cross_hits_five_cells() {
    let cells = aoe_cells(
        Coord::new(5, 5),
        Coord::new(5, 5),
        AoeShape::Cross,
        (10, 10),
    );
    assert_eq!(cells.len(), 5);
    assert!(cells.contains(&Coord::new(5, 5)));
    assert!(cells.contains(&Coord::new(4, 5)));
    assert!(cells.contains(&Coord::new(6, 5)));
    assert!(cells.contains(&Coord::new(5, 4)));
    assert!(cells.contains(&Coord::new(5, 6)));
}

#[test]
fn aoe_radius_one_hits_nine_cells() {
    let cells = aoe_cells(
        Coord::new(5, 5),
        Coord::new(5, 5),
        AoeShape::Radius(1),
        (10, 10),
    );
    assert_eq!(cells.len(), 9);
    // Center + 8 neighbours in 3x3 block.
    for dx in -1..=1 {
        for dy in -1..=1 {
            assert!(cells.contains(&Coord::new(5 + dx, 5 + dy)));
        }
    }
}

#[test]
fn aoe_cross_at_corner_clamps_to_bounds() {
    let cells = aoe_cells(
        Coord::new(0, 0),
        Coord::new(0, 0),
        AoeShape::Cross,
        (10, 10),
    );
    // Corner has only 2 orthogonal neighbours + self = 3 cells.
    assert_eq!(cells.len(), 3);
    assert!(cells.contains(&Coord::new(0, 0)));
    assert!(cells.contains(&Coord::new(1, 0)));
    assert!(cells.contains(&Coord::new(0, 1)));
}

// ── In-range spellcard resolution (#4) ───────────────────────────────────

#[test]
fn reimu_dream_seal_in_range_hits_target() {
    let mut world = World::new(10, 10);
    // Reimu at (3,3), Cirno at (5,5) — distance 2, within range 4.
    world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(3, 3));
    world.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    let initial_hp = world.entities.get(&1).unwrap().hp;

    let (result, events) = step(
        world,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 0, // Dream Seal: range 4, Single, damage 10
            target: Coord::new(5, 5),
        },
    );
    assert!(events.contains(&Event::Stepped));
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Damage {
            target: 1,
            amount: 10
        }
    )));
    assert_eq!(result.entities.get(&1).unwrap().hp, initial_hp - 10);
}

#[test]
fn out_of_range_spellcard_rejected() {
    let mut world = World::new(10, 10);
    // Reimu at (0,0), target at (9,9) — distance 9, beyond range 4.
    world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    let original = world.clone();

    let (result, events) = step(
        world,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 0, // Dream Seal: range 4
            target: Coord::new(9, 9),
        },
    );
    assert_eq!(
        result, original,
        "out-of-range spell leaves state unchanged"
    );
    assert_eq!(events, vec![Event::Rejected]);
}

#[test]
fn marisa_master_spark_beam_hits_everyone_in_line() {
    let mut world = World::new(10, 10);
    // Marisa at (0,0); two enemies near target (5,0).
    world.spawn_entity(
        0,
        MARISA,
        hakurei_core::world::FACTION_FOREST,
        Coord::new(0, 0),
    );
    world.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 0));
    world.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(4, 0));
    let hp1 = world.entities.get(&1).unwrap().hp;
    let hp2 = world.entities.get(&2).unwrap().hp;

    // Master Spark: range 6, 8-cell beam, damage 15. Target (5,0).
    let (result, _events) = step(
        world,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 0,
            target: Coord::new(5, 0),
        },
    );
    // Cross hits (5,0) and its 4 orthogonal neighbours: (4,0), (6,0), (5,1), (5,-1 invalid).
    // Entity 1 at (5,0) and entity 2 at (4,0) should both be hit.
    assert_eq!(result.entities.get(&1).unwrap().hp, hp1 - 15);
    assert_eq!(result.entities.get(&2).unwrap().hp, hp2 - 15);
}

#[test]
fn reimu_yin_orb_radius_aoe_hits_cluster() {
    let mut world = World::new(10, 10);
    // Reimu at (3,3), three Cirnos clustered around (5,5).
    world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(3, 3));
    world.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    world.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(6, 5));
    world.spawn_entity(3, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 6));
    let hps: Vec<u32> = [1, 2, 3]
        .iter()
        .map(|&i| world.entities.get(&i).unwrap().hp)
        .collect();

    // Yin Orb: range 2, Radius(1), damage 8. Target (5,5).
    // (3,3)→(5,5) distance 2, within range.
    let (result, _events) = step(
        world,
        Command::ApplySpellcard {
            caster: 0,
            card_index: 1, // Hakurei/Yin Orb
            target: Coord::new(5, 5),
        },
    );
    // Radius(1) around (5,5) = 3×3 block, all three Cirnos are within it.
    for (i, original_hp) in hps.iter().enumerate() {
        let entity_id = (i + 1) as u32;
        assert_eq!(
            result.entities.get(&entity_id).unwrap().hp,
            *original_hp - 8,
            "entity {} should take 8 damage",
            entity_id
        );
    }
}
