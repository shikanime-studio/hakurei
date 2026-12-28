//! What players can carry. For now these are materials, which the duels of each
//! region give (docs/design/gdd.md, "Economy and social life").

/// Something a player can have several of. Items never make a duel easier by
/// themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// Saved with the players, so it never changes.
    pub id: &'static str,
    pub name: &'static str,
    /// One character that stands for it.
    pub sign: &'static str,
    /// The region whose duels give it.
    pub zone: &'static str,
    pub about: &'static str,
}

/// How many of the region's material each winner of a duel finds.
pub const MATERIALS_PER_WIN: u32 = 2;

pub const ITEMS: &[Item] = &[
    Item {
        id: "forest_mushroom",
        name: "Forest mushroom",
        sign: "茸",
        zone: "forest_of_magic",
        about: "Glows a little. Marisa swears that this kind is safe.",
    },
    Item {
        id: "lake_ice",
        name: "Lake ice",
        sign: "氷",
        zone: "misty_lake",
        about: "Does not melt while a fairy is proud of it.",
    },
    Item {
        id: "mansion_tea",
        name: "Mansion tea",
        sign: "茶",
        zone: "scarlet_devil_mansion",
        about: "Red, fragrant, and best drunk without asking what is in it.",
    },
    Item {
        id: "mountain_scrap",
        name: "Mountain scrap",
        sign: "鉄",
        zone: "youkai_mountain",
        about: "Left over from a kappa's workshop. It still ticks.",
    },
    Item {
        id: "green_bamboo",
        name: "Green bamboo",
        sign: "竹",
        zone: "bamboo_forest",
        about: "Cut today, and already longer than this morning.",
    },
    Item {
        id: "spirit_petal",
        name: "Spirit petal",
        sign: "桜",
        zone: "netherworld",
        about: "A cherry petal that is cold to the touch.",
    },
    Item {
        id: "spring_salt",
        name: "Hot spring salt",
        sign: "塩",
        zone: "former_hell",
        about: "The oni use it for baths, and for drinks.",
    },
    Item {
        id: "spider_lily",
        name: "Spider lily",
        sign: "花",
        zone: "muenzuka",
        about: "It flowers where nobody comes to visit.",
    },
];

pub fn find_item(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.id == id)
}

/// What the duels of a region give.
pub fn material_of(zone: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.zone == zone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PlaceKind, ZONES, find_zone};

    #[test]
    fn every_region_with_a_duel_gives_one_material() {
        for zone in ZONES {
            let given = ITEMS.iter().filter(|item| item.zone == zone.id).count();
            assert!(given <= 1, "{}", zone.id);
            let fights = |kind| matches!(kind, PlaceKind::Encounter { .. });
            let duels = zone.places.iter().any(|place| fights(place.kind));
            assert!(!duels || given == 1, "{}", zone.id);
        }
        for item in ITEMS {
            assert!(find_zone(item.zone).is_some(), "{}", item.id);
            assert_eq!(find_item(item.id), Some(item), "ids are unique");
        }
    }
}
