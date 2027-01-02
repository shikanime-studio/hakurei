//! The ground where two players spar. Neither has allies, and nobody gets hurt.

use hakurei_core::world::character::ClassId;
use hakurei_core::world::scenario::{Scenario, Spawn};
use hakurei_core::world::{FACTION_HAKUREI, FACTION_MOUNTAIN, World};

pub const SPARRING: &str = "sparring";

/// The player who was asked has the first turn: the other chose the moment.
pub const SPAR_GUEST: u32 = 0;
pub const SPAR_HOST: u32 = 1;

/// More health for the one who has the second turn. Over all pairs of ranked decks,
/// played by the server, each then wins as often as the other (106 to 108 do that);
/// with 100 the first one wins 40 of 64.
const SECOND_TURN_HP: u32 = 107;

/// A fresh board with the characters of two players.
pub fn sparring_ground(host: ClassId, guest: ClassId) -> World {
    let spawn = |id, class, faction, pos, hp_override| Spawn {
        id,
        class,
        faction,
        pos,
        hp_override,
    };
    let ground = Scenario {
        name: SPARRING,
        description: "1v1: two players",
        width: 10,
        height: 10,
        spawns: vec![
            spawn(SPAR_GUEST, guest, FACTION_MOUNTAIN, (7, 2), None),
            spawn(
                SPAR_HOST,
                host,
                FACTION_HAKUREI,
                (2, 7),
                Some(SECOND_TURN_HP),
            ),
        ],
    };
    ground.build().expect("the sparring ground is valid")
}
