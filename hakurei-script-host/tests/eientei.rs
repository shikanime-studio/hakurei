//! The night of Eientei as it ships: the built `night.wasm` against its source,
//! and what it does to a duel.

use eientei_night::{EVERY, FIRST, night};
use hakurei_content::{apply_enemy_tier_scaling, catalog, find_scenario};
use hakurei_core::world::character::is_player_faction;
use hakurei_core::world::{Command, World, ai, step};
use hakurei_script::{Fighter, Turn};
use hakurei_script_host::Scripts;

const KAGUYA: u32 = 2;

fn scripts() -> Scripts {
    Scripts::new(catalog()).expect("the shipped scripts are sound")
}

/// The duel in the veranda, with opponents who last.
fn duel() -> World {
    let mut world = find_scenario("eientei_moon").build().unwrap();
    apply_enemy_tier_scaling(&mut world, 1, "eientei_moon");
    for entity in world.entities.values_mut() {
        (entity.hp, entity.max_hp) = (9_000, 9_000);
    }
    world
}

fn next(scripts: &Scripts, world: World) -> World {
    let active = &world.entities[&world.active_entity];
    if is_player_faction(active.faction) {
        step(world, Command::EndTurn).0
    } else {
        ai::play_turn(scripts.begin_turn(world))
    }
}

/// Fails when somebody changed the source and did not run
/// `pack-scripts/build.sh`.
#[test]
fn the_built_script_does_what_its_source_says() {
    let scripts = scripts();
    let mut world = duel();
    world.active_entity = KAGUYA;
    for turn in 0..40 {
        // Somebody else is near in every other turn.
        world.entities.get_mut(&0).unwrap().pos.x = turn % 2 * 8;
        let script = world.entities[&KAGUYA].script.clone().unwrap();
        let fighter = |e: &hakurei_core::world::Entity| Fighter {
            id: e.id,
            class: e.class,
            foe: is_player_faction(e.faction),
            x: e.pos.x,
            y: e.pos.y,
            hp: e.hp,
            max_hp: e.max_hp,
        };
        let expected = night(Turn {
            me: KAGUYA,
            width: world.width,
            height: world.height,
            memory: script.memory,
            cards: script.cards.iter().map(|c| c.name.to_string()).collect(),
            fighters: world.entities.values().map(fighter).collect(),
        });
        world.declared.clear();
        world = scripts.begin_turn(world);
        let script = world.entities[&KAGUYA].script.as_ref().unwrap();
        assert_eq!(script.memory, expected.memory, "turn {turn}");
        let declared = world.declared.first().map(|d| d.card.name.clone());
        let card = expected.declare.map(|d| script.cards[d.card].name.clone());
        assert_eq!(declared, card, "turn {turn}");
    }
}

#[test]
fn slow_play_costs_time() {
    let scripts = scripts();
    let mut world = duel();
    let (mut turns, mut seen) = (0, Vec::new());
    while turns < FIRST + EVERY * 3 {
        let hers = world.active_entity == KAGUYA;
        world = next(&scripts, world);
        if hers {
            turns += 1;
            let mine = world.entities[&KAGUYA].script.as_ref().unwrap();
            let declared = world.declared.iter().map(|d| &d.card);
            if let Some(card) = declared.into_iter().find(|c| mine.cards.contains(c)) {
                seen.push((turns, card.name.to_string()));
            }
        }
    }
    let watch = |n, name: &str| (FIRST + EVERY * n, name.to_owned());
    assert_eq!(
        seen,
        [
            watch(0, "It Is Still Early"),
            watch(1, "Nobody Is Tired Yet"),
            watch(2, "Dawn Can Wait"),
            watch(3, "Dawn Can Wait"),
        ]
    );
}

/// Another server goes on with a saved battle, and runs the script itself.
#[test]
fn a_restored_duel_goes_on_the_same() {
    let (here, there) = (scripts(), scripts());
    let mut world = duel();
    for _ in 0..60 {
        let saved = serde_json::to_string(&world).unwrap();
        let restored: World = serde_json::from_str(&saved).unwrap();
        let moved = next(&there, restored);
        world = next(&here, world);
        assert_eq!(moved, world);
    }
}

#[test]
fn a_duel_goes_on_after_its_pack_is_gone() {
    let mut world = duel();
    world.active_entity = KAGUYA;
    let script = world.entities.get_mut(&KAGUYA).unwrap().script.as_mut();
    script.unwrap().name = "gone/night".into();
    assert_eq!(scripts().begin_turn(world.clone()), world);
}
