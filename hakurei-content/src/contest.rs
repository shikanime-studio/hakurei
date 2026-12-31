//! The sides that compete for faith, and the regions they compete for
//! (docs/design/gdd.md, "Faction contests"). The Hakurei Shrine takes no side.

use crate::zones::{Zone, ZoneRole, fight_place, zones};

/// A group that players can support. It changes nothing in a duel, and not which
/// characters somebody plays.
#[derive(Debug, PartialEq, Eq)]
pub struct Side {
    pub id: &'static str,
    /// As in "The magicians lead here".
    pub name: &'static str,
    /// Its own region.
    pub home: &'static str,
    /// On its banner.
    pub sign: &'static str,
    /// Of its banners and lanterns.
    pub color: u32,
    pub about: &'static str,
}

pub const SIDES: &[Side] = &[
    Side {
        id: "magicians",
        name: "The magicians",
        home: "forest_of_magic",
        sign: "魔",
        color: 0x7a4fc0,
        about: "They live between mushrooms and books, borrow what they like, and believe that \
                enough magic solves everything.",
    },
    Side {
        id: "mountain",
        name: "The mountain folk",
        home: "youkai_mountain",
        sign: "山",
        color: 0x2f8f5b,
        about: "Tengu, kappa and two gods who moved in with their lake. They have rules, a \
                newspaper, and an opinion about everybody below.",
    },
];

/// The faith that each winner of a duel earns for their side in a contested
/// region.
pub const FAITH_PER_WIN: u32 = 2;

/// The same while the other side leads the region, so that nobody leads forever.
pub const FAITH_PER_WIN_BEHIND: u32 = 3;

pub fn find_side(id: &str) -> Option<&'static Side> {
    SIDES.iter().find(|side| side.id == id)
}

/// The regions that the sides compete for.
pub fn contested() -> impl Iterator<Item = &'static Zone> {
    zones().iter().filter(|zone| zone.role == ZoneRole::Pvp)
}

/// The contested region where a duel is fought, if it is in one.
pub fn contested_by(scenario: &str) -> Option<&'static Zone> {
    let (zone, _) = fight_place(scenario)?;
    (zone.role == ZoneRole::Pvp).then_some(zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_side_has_a_home_to_defend_and_a_duel_there() {
        let contested: Vec<_> = contested().map(|zone| zone.id).collect();
        for side in SIDES {
            assert!(contested.contains(&side.home), "{}", side.id);
            assert_eq!(find_side(side.id), Some(side));
        }
        assert_eq!(contested.len(), SIDES.len());
        assert_eq!(contested_by("skirmish").unwrap().id, "forest_of_magic");
        let mountain = contested_by("mountain_patrol").unwrap();
        assert_eq!(mountain.id, "youkai_mountain");
        assert!(contested_by("misty_lake").is_none());
    }
}
