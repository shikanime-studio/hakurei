//! What players can carry: materials, which the duels of each region give, and
//! what they make of them (docs/design/gdd.md, "Economy and social life").

use hakurei_core::world::World;
use hakurei_core::world::types::EntityId;

/// Something a player can have several of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// Saved with the players, so it never changes.
    pub id: &'static str,
    pub name: &'static str,
    /// One character that stands for it.
    pub sign: &'static str,
    /// The region whose duels give it, or where players make it.
    pub zone: &'static str,
    pub kind: ItemKind,
    pub about: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// What players pay with on the market.
    Money,
    Material,
    /// Players make it, and use it up by taking it to a duel.
    Craft {
        /// Item ids and how many of each, ordered by id.
        needs: &'static [(&'static str, u32)],
        help: Help,
    },
}

/// The small thing that an item changes for one character in one duel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Help {
    /// More HP.
    Health(u32),
    /// More AP in the first turn only.
    FirstTurn(u32),
    /// More MP in every turn.
    Steps(u32),
}

impl Help {
    /// Give it to a character before their first turn.
    pub fn apply(self, world: &mut World, id: EntityId) {
        let begins = world.active_entity == id;
        let Some(entity) = world.entities.get_mut(&id) else {
            return;
        };
        match self {
            Self::Health(hp) => {
                entity.max_hp += hp;
                entity.hp += hp;
            }
            Self::FirstTurn(ap) if begins => entity.ap += ap,
            // Graze becomes AP when the next turn starts.
            Self::FirstTurn(ap) => entity.graze += ap,
            Self::Steps(mp) => {
                entity.mp += mp;
                if let Some((_, budget)) = &mut entity.budget {
                    *budget += mp;
                }
            }
        }
    }
}

/// How many of the region's material each winner of a duel finds.
pub const MATERIALS_PER_WIN: u32 = 2;

/// The money of the game, by its item id.
pub const OFFERING: &str = "offering";

/// How many of them each winner of a duel finds.
pub const OFFERINGS_PER_WIN: u32 = 10;

/// The region where players buy and sell.
pub const MARKET_ZONE: &str = "human_village";

/// The place where players give offerings away, and its region.
pub const DONATION_BOX: &str = "shrine_donation_box";
pub const DONATION_ZONE: &str = "hakurei_shrine";

/// How long a lot waits for a buyer.
pub const MARKET_DAYS: i32 = 7;

/// The most of an item in one lot, and its highest price.
pub const LOT_COUNT_MAX: u32 = 999;
pub const LOT_PRICE_MAX: u32 = 1_000_000;

/// What the market keeps of a price: one offering of every 20, rounded up. It
/// takes money out of the game, which duels bring in.
pub const fn market_fee(price: u32) -> u32 {
    price.div_ceil(20)
}

pub const ITEMS: &[Item] = &[
    Item {
        id: OFFERING,
        name: "Offering",
        sign: "銭",
        zone: "hakurei_shrine",
        kind: ItemKind::Money,
        about: "A coin for the donation box, or for the market.",
    },
    Item {
        id: "forest_mushroom",
        name: "Forest mushroom",
        sign: "茸",
        zone: "forest_of_magic",
        kind: ItemKind::Material,
        about: "Glows a little. Marisa swears that this kind is safe.",
    },
    Item {
        id: "lake_ice",
        name: "Lake ice",
        sign: "氷",
        zone: "misty_lake",
        kind: ItemKind::Material,
        about: "Does not melt while a fairy is proud of it.",
    },
    Item {
        id: "mansion_tea",
        name: "Mansion tea",
        sign: "茶",
        zone: "scarlet_devil_mansion",
        kind: ItemKind::Material,
        about: "Red, fragrant, and best drunk without asking what is in it.",
    },
    Item {
        id: "mountain_scrap",
        name: "Mountain scrap",
        sign: "鉄",
        zone: "youkai_mountain",
        kind: ItemKind::Material,
        about: "Left over from a kappa's workshop. It still ticks.",
    },
    Item {
        id: "green_bamboo",
        name: "Green bamboo",
        sign: "竹",
        zone: "bamboo_forest",
        kind: ItemKind::Material,
        about: "Cut today, and already longer than this morning.",
    },
    Item {
        id: "spirit_petal",
        name: "Spirit petal",
        sign: "桜",
        zone: "netherworld",
        kind: ItemKind::Material,
        about: "A cherry petal that is cold to the touch.",
    },
    Item {
        id: "spring_salt",
        name: "Hot spring salt",
        sign: "塩",
        zone: "former_hell",
        kind: ItemKind::Material,
        about: "The oni use it for baths, and for drinks.",
    },
    Item {
        id: "spider_lily",
        name: "Spider lily",
        sign: "花",
        zone: "muenzuka",
        kind: ItemKind::Material,
        about: "It flowers where nobody comes to visit.",
    },
    Item {
        id: "paper_ward",
        name: "Paper ward",
        sign: "札",
        zone: "hakurei_shrine",
        kind: ItemKind::Craft {
            needs: &[("green_bamboo", 2), ("spider_lily", 1), ("spirit_petal", 1)],
            help: Help::Health(10),
        },
        about: "10 more HP for one duel.",
    },
    Item {
        id: "mushroom_tonic",
        name: "Mushroom tonic",
        sign: "薬",
        zone: "forest_of_magic",
        kind: ItemKind::Craft {
            needs: &[("forest_mushroom", 2), ("lake_ice", 1), ("mansion_tea", 1)],
            help: Help::FirstTurn(2),
        },
        about: "2 more AP in the first turn of one duel.",
    },
    Item {
        id: "kappa_springs",
        name: "Kappa springs",
        sign: "靴",
        zone: "youkai_mountain",
        kind: ItemKind::Craft {
            needs: &[("mountain_scrap", 2), ("spring_salt", 1)],
            help: Help::Steps(1),
        },
        about: "1 more MP in every turn of one duel.",
    },
];

/// The items that players make.
pub fn crafts() -> impl Iterator<Item = &'static Item> {
    let made = |item: &&Item| matches!(item.kind, ItemKind::Craft { .. });
    ITEMS.iter().filter(made)
}

pub fn find_item(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.id == id)
}

/// What the duels of a region give.
pub fn material_of(zone: &str) -> Option<&'static Item> {
    let mut materials = ITEMS.iter().filter(|i| i.kind == ItemKind::Material);
    materials.find(|item| item.zone == zone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PlaceKind, find_zone, zones};

    #[test]
    fn every_region_with_a_duel_gives_one_material() {
        for zone in zones() {
            let materials = ITEMS.iter().filter(|i| i.kind == ItemKind::Material);
            let given = materials.filter(|item| item.zone == zone.id).count();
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

    #[test]
    fn the_market_keeps_a_twentieth() {
        let fees = [1, 20, 21, 40, 1000].map(market_fee);
        assert_eq!(fees, [1, 1, 2, 2, 50]);
        assert!(find_zone(MARKET_ZONE).is_some());
        let (zone, _) = crate::find_place(DONATION_BOX).unwrap();
        assert_eq!(zone.id, DONATION_ZONE);
        assert_eq!(find_item(OFFERING).unwrap().kind, ItemKind::Money);
    }

    #[test]
    fn crafts_need_every_material_there_is() {
        let mut used = std::collections::BTreeSet::new();
        for craft in crafts() {
            let ItemKind::Craft { needs, .. } = craft.kind else {
                unreachable!();
            };
            assert!(needs.is_sorted(), "{}: locks bags in order", craft.id);
            for (id, count) in needs {
                assert_eq!(find_item(id).unwrap().kind, ItemKind::Material);
                assert!(*count > 0);
                used.insert(*id);
            }
        }
        let materials = ITEMS.iter().filter(|i| i.kind == ItemKind::Material);
        assert_eq!(used.len(), materials.count());
    }

    #[test]
    fn help_reaches_whoever_brings_it() {
        let world = crate::find_scenario("skirmish").build().unwrap();
        let first = world.active_entity;
        let second = world.turn_order[1];
        let help = |help: Help, id| {
            let mut world = world.clone();
            help.apply(&mut world, id);
            world
        };
        let before = &world.entities[&first];
        let ward = help(Help::Health(10), first);
        let ward = &ward.entities[&first];
        assert_eq!((ward.hp, ward.max_hp), (before.hp + 10, before.max_hp + 10));

        let end = |world: World| {
            use hakurei_core::world::{Command, step};
            step(world, Command::EndTurn).0
        };
        let plain = end(world.clone()).entities[&second].clone();
        let tonic = help(Help::FirstTurn(2), first);
        assert_eq!(tonic.entities[&first].ap, before.ap + 2);
        let tonic = end(help(Help::FirstTurn(2), second));
        assert_eq!(tonic.entities[&second].ap, plain.ap + 2);
        let springs = end(help(Help::Steps(1), second));
        assert_eq!(springs.entities[&second].mp, plain.mp + 1);
    }
}
