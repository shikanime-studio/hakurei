//! The regions of Gensokyo and the places in them. This is pure data; `land`
//! joins the regions into the one map that players walk on
//! (`docs/design/world-map.md`).

use hakurei_core::world::grid::{Coord, chebyshev};

/// Role a region plays in the open world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneRole {
    /// Safe hub: login/return point, no combat.
    Hub,
    /// PvE locale: encounters available.
    Pve,
    /// Faction-contested territory.
    Pvp,
    /// Canon region whose chapter hasn't shipped yet.
    Planned,
}

/// What covers one cell of the land. The character is its symbol in
/// [`Zone::ground`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terrain {
    /// `.`
    Grass,
    /// `"`
    Flowers,
    /// `,`
    Path,
    /// `=`: boards, stone or a bridge.
    Floor,
    /// `T`
    Tree,
    /// `B`
    Bamboo,
    /// `^`
    Rock,
    /// `~`
    Water,
    /// `#`: part of a building.
    Wall,
    /// `o`: the ground under a place.
    Place,
}

impl Terrain {
    fn from_symbol(symbol: u8) -> Option<Self> {
        Some(match symbol {
            b'.' => Self::Grass,
            b'"' => Self::Flowers,
            b',' => Self::Path,
            b'=' => Self::Floor,
            b'T' => Self::Tree,
            b'B' => Self::Bamboo,
            b'^' => Self::Rock,
            b'~' => Self::Water,
            b'#' => Self::Wall,
            b'o' => Self::Place,
            _ => return None,
        })
    }

    pub fn walkable(self) -> bool {
        matches!(self, Self::Grass | Self::Flowers | Self::Path | Self::Floor)
    }
}

/// What a player finds at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceKind {
    /// Something to look at.
    Landmark,
    /// Somebody to talk to.
    Person,
    /// A battle that starts when a player asks for it.
    Encounter { scenario: &'static str },
}

/// A named spot in a zone.
pub struct Place {
    /// Unique in the whole world, not only in its zone.
    pub id: &'static str,
    pub name: &'static str,
    /// The cell of the zone's [`Zone::ground`] it covers.
    pub pos: (i32, i32),
    pub kind: PlaceKind,
    /// One line for a player who stands there.
    pub about: &'static str,
}

/// A road from one zone to another.
pub struct Road {
    pub to: &'static str,
    /// The open cell at the edge of the zone's ground where it begins.
    pub gate: (i32, i32),
}

/// One region of Gensokyo. The land around its ground belongs to it too, up to
/// where another region is nearer.
pub struct Zone {
    pub id: &'static str,
    pub name: &'static str,
    pub role: ZoneRole,
    /// Canon source (game that established the region).
    pub source: &'static str,
    /// One line for a player who arrives.
    pub about: &'static str,
    /// The cell of the land under the north corner of `ground`.
    pub origin: (i32, i32),
    /// The neighbours that roads lead to. Each has the road back.
    pub roads: &'static [Road],
    /// The heart of the zone, one [`Terrain`] symbol for each cell, north row
    /// first.
    pub ground: &'static [&'static str],
    pub places: &'static [Place],
}

impl Zone {
    /// Width and height of the ground in cells.
    pub fn size(&self) -> (i32, i32) {
        (self.ground[0].len() as i32, self.ground.len() as i32)
    }

    /// Where a cell of the ground lies in the land.
    pub fn cell(&self, (x, y): (i32, i32)) -> Coord {
        Coord::new(self.origin.0 + x, self.origin.1 + y)
    }

    /// What the ground has at a cell of the land, or `None` beside it.
    pub fn ground_at(&self, cell: Coord) -> Option<Terrain> {
        let (x, y) = (cell.x - self.origin.0, cell.y - self.origin.1);
        let row = self.ground.get(usize::try_from(y).ok()?)?;
        Terrain::from_symbol(*row.as_bytes().get(usize::try_from(x).ok()?)?)
    }

    pub fn leads_to(&self, zone: &str) -> bool {
        self.roads.iter().any(|road| road.to == zone)
    }

    /// The place a player on `cell` can use: one step away. Places lie far
    /// enough apart that there is only one.
    pub fn place_at(&self, cell: Coord) -> Option<&'static Place> {
        self.places
            .iter()
            .find(|p| chebyshev(self.cell(p.pos), cell) <= 1)
    }

    /// Where a player stands whose own cell is not open ground.
    pub fn entrance(&self) -> Coord {
        self.cell(self.roads[0].gate)
    }
}

/// Login/return point (lore §6: crossing the barrier).
pub const ZONE_SHRINE: &str = "hakurei_shrine";

/// Where in the shrine that is: on the path behind the torii.
pub const SHRINE_CELL: Coord = Coord { x: 142, y: 76 };

/// Look up a zone by id.
pub fn find_zone(id: &str) -> Option<&'static Zone> {
    ZONES.iter().find(|z| z.id == id)
}

/// Look up a place, and the zone it is in, by the id of the place.
pub fn find_place(id: &str) -> Option<(&'static Zone, &'static Place)> {
    ZONES
        .iter()
        .find_map(|z| Some((z, z.places.iter().find(|p| p.id == id)?)))
}

/// Where a scenario is fought: its encounter on the map, or else the place of
/// the story step that it decides.
pub fn fight_place(scenario: &str) -> Option<(&'static Zone, &'static Place)> {
    let encounter = ZONES
        .iter()
        .flat_map(|zone| zone.places.iter().map(move |place| (zone, place)))
        .find(|(_, place)| {
            matches!(place.kind, PlaceKind::Encounter { scenario: s } if s == scenario)
        });
    encounter.or_else(|| {
        crate::STEPS
            .iter()
            .find(|step| matches!(step.objective, crate::Objective::Win(s) if s == scenario))
            .map(|step| step.at())
    })
}

/// Every zone (`lore.md` §2). Descriptions are original writing.
pub const ZONES: &[Zone] = &[
    Zone {
        id: "hakurei_shrine",
        name: "Hakurei Shrine",
        role: ZoneRole::Hub,
        source: "TH01",
        about: "The shrine on the edge of the Great Hakurei Barrier. Every journey starts here, and every defeat ends here.",
        origin: (134, 68),
        roads: &[
            Road {
                to: "human_village",
                gate: (0, 6),
            },
            Road {
                to: "forest_of_magic",
                gate: (8, 13),
            },
            Road {
                to: "misty_lake",
                gate: (7, 0),
            },
            Road {
                to: "youkai_mountain",
                gate: (0, 2),
            },
        ],
        ground: &[
            "TTTTTTT,TTTTTTTTTT",
            "TTT....,...TTTTTTT",
            ",,,,...,.....TTTTT",
            "TT.,,,,,,,,....TTT",
            r#"TT..."...,..o..TTT"#,
            r#"T.."....,.=====.TT"#,
            ",,,,,,,,,,=###=.TT",
            "T.......,,=###=.TT",
            r#"T.."....,.==o==.TT"#,
            "TT......,,,,,..TTT",
            r#"TT.."...,....."TTT"#,
            "TT......,..o...TTT",
            "TTTT....,....TTTTT",
            "TTTTTTTT,TTTTTTTTT",
        ],
        places: &[
            Place {
                id: "shrine_reimu",
                name: "Reimu Hakurei",
                pos: (12, 4),
                kind: PlaceKind::Person,
                about: "The shrine maiden sweeps the same three leaves and watches who comes up the stairs.",
            },
            Place {
                id: "shrine_donation_box",
                name: "Donation box",
                pos: (12, 8),
                kind: PlaceKind::Landmark,
                about: "Empty, as always. A small sign suggests that this is your fault.",
            },
            Place {
                id: "shrine_torii",
                name: "Torii gate",
                pos: (11, 11),
                kind: PlaceKind::Landmark,
                about: "Beyond the gate the air shimmers. The outside world is one step and a whole common sense away.",
            },
        ],
    },
    Zone {
        id: "human_village",
        name: "Human Village",
        role: ZoneRole::Hub,
        source: "TH13",
        about: "The only town of humans in Gensokyo. Nobody fights here.",
        origin: (86, 75),
        roads: &[
            Road {
                to: "hakurei_shrine",
                gate: (17, 7),
            },
            Road {
                to: "bamboo_forest",
                gate: (6, 13),
            },
        ],
        ground: &[
            "TTTTTTTTTTTTTTTTTT",
            "T....##....##...TT",
            "T.##.##.o..##.##.T",
            "T.##..,,,,,,..##.T",
            "T.....,....,.....T",
            r#"T."...,.##.,..##.T"#,
            "T..o..,.##.,..##.T",
            "T.....,....,,,,,,,",
            "T.##..,,,,,,.....T",
            r#"T.##..,....,..".TT"#,
            "T.....,.o..,.##..T",
            r#"TT..".,....".##.TT"#,
            "TTT...,......TTTTT",
            "TTTTTT,TTTTTTTTTTT",
        ],
        places: &[
            Place {
                id: "village_school",
                name: "Keine Kamishirasawa",
                pos: (8, 2),
                kind: PlaceKind::Person,
                about: "The teacher of the village school. Her history lessons are thorough, and so is her headbutt.",
            },
            Place {
                id: "village_archive",
                name: "Hieda no Akyuu",
                pos: (3, 6),
                kind: PlaceKind::Person,
                about: "The ninth child of Hieda remembers everything she has ever seen, and writes it down.",
            },
            Place {
                id: "village_statue",
                name: "Dragon statue",
                pos: (8, 10),
                kind: PlaceKind::Landmark,
                about: "The eyes of the statue change colour with tomorrow's weather. Today they are undecided.",
            },
        ],
    },
    Zone {
        id: "forest_of_magic",
        name: "Forest of Magic",
        role: ZoneRole::Pvp,
        source: "stable-canon",
        about: "Damp, dark and full of spores that make magicians stronger and everyone else dizzy.",
        origin: (109, 89),
        roads: &[
            Road {
                to: "hakurei_shrine",
                gate: (17, 4),
            },
            Road {
                to: "misty_lake",
                gate: (6, 0),
            },
            Road {
                to: "muenzuka",
                gate: (10, 13),
            },
        ],
        ground: &[
            "TTTTTT,TTTTTTTTTTT",
            "TTT.T.,,..TT..TTTT",
            "TT.o...,....T...TT",
            "T..T...,.TT....T.T",
            "TT.....,,,,,,,,,,,",
            "T..TT.....,..T...T",
            "T.......T.,.....TT",
            "TT..T.....,.T.o.TT",
            "T.....TT..,.....TT",
            "T.o.......,..T...T",
            "T....T..T.,...o.TT",
            "TT........,....TTT",
            "TTT.T..T..,...TTTT",
            "TTTTTTTTTT,TTTTTTT",
        ],
        places: &[
            Place {
                id: "forest_marisa",
                name: "Marisa Kirisame",
                pos: (3, 2),
                kind: PlaceKind::Person,
                about: "An ordinary magician outside a house that is mostly borrowed books.",
            },
            Place {
                id: "forest_clearing",
                name: "Fairy clearing",
                pos: (14, 7),
                kind: PlaceKind::Encounter {
                    scenario: "skirmish",
                },
                about: "Two ice fairies have claimed this clearing and will duel anyone who disagrees.",
            },
            Place {
                id: "forest_alice",
                name: "Alice Margatroid",
                pos: (2, 9),
                kind: PlaceKind::Person,
                about: "A row of dolls pours the tea. Their owner pretends not to be watching you.",
            },
            Place {
                id: "forest_mushrooms",
                name: "Giant mushrooms",
                pos: (14, 10),
                kind: PlaceKind::Landmark,
                about: "They glow faintly and smell of soup. Do not make soup.",
            },
        ],
    },
    Zone {
        id: "misty_lake",
        name: "Misty Lake",
        role: ZoneRole::Pve,
        source: "TH06",
        about: "At midday the mist is so thick that the far shore is a rumour.",
        origin: (103, 53),
        roads: &[
            Road {
                to: "hakurei_shrine",
                gate: (17, 11),
            },
            Road {
                to: "forest_of_magic",
                gate: (6, 13),
            },
            Road {
                to: "scarlet_devil_mansion",
                gate: (8, 0),
            },
        ],
        ground: &[
            "TTTTTTTT,TTTTTTTTT",
            "TT......,......TTT",
            r#"T...".~~,~~~....TT"#,
            "T...~~~~=~~~~~...T",
            "T..~~~~~=~~~~~~..T",
            "T.~~~~~~=~~~~~~~.T",
            "T.~~~~~~=~~~~~~~.T",
            "T..~~~~~=~~~~~~..T",
            "T...~~~~=~~~~....T",
            "T....~~~,~~...o..T",
            r#"T..."...,........T"#,
            "T..o..,,,,,,,,,,,,",
            r#"TTT...,.....".TTTT"#,
            "TTTTTT,TTTTTTTTTTT",
        ],
        places: &[
            Place {
                id: "lake_ice",
                name: "Frozen shallows",
                pos: (14, 9),
                kind: PlaceKind::Encounter {
                    scenario: "misty_lake",
                },
                about: "The water here is frozen in the middle of a wave. Somebody is giggling behind it.",
            },
            Place {
                id: "lake_shore",
                name: "Lake shore",
                pos: (3, 11),
                kind: PlaceKind::Landmark,
                about: "Small waves, cold sand, and one very old fishing rod.",
            },
        ],
    },
    Zone {
        id: "scarlet_devil_mansion",
        name: "Scarlet Devil Mansion",
        role: ZoneRole::Pve,
        source: "TH06",
        about: "A mansion with very few windows and one very important resident.",
        origin: (94, 27),
        roads: &[Road {
            to: "misty_lake",
            gate: (8, 13),
        }],
        ground: &[
            "##################",
            "#===============##",
            "#=####==o==####==#",
            "#================#",
            "#=o====###===o===#",
            "#======###=======#",
            "#================#",
            "###=####=####=####",
            "#######===########",
            r#"T.."....,....".."T"#,
            "T.......,........T",
            r#"T..".o..,...."...T"#,
            "TT......,.......TT",
            "TTTTTTTT,TTTTTTTTT",
        ],
        places: &[
            Place {
                id: "mansion_hall",
                name: "Throne of the Scarlet Devil",
                pos: (8, 2),
                kind: PlaceKind::Encounter {
                    scenario: "scarlet_devil_mansion",
                },
                about: "Remilia Scarlet has been expecting you. She says that she always is.",
            },
            Place {
                id: "mansion_library",
                name: "Patchouli Knowledge",
                pos: (2, 4),
                kind: PlaceKind::Person,
                about: "The librarian does not look up. The books do.",
            },
            Place {
                id: "mansion_clock",
                name: "Stopped clock",
                pos: (13, 4),
                kind: PlaceKind::Landmark,
                about: "Every clock in the mansion shows the same minute. The chief maid keeps it that way.",
            },
            Place {
                id: "mansion_gate",
                name: "Hong Meiling",
                pos: (5, 11),
                kind: PlaceKind::Person,
                about: "The gatekeeper stands perfectly still, with her eyes closed. She may be meditating.",
            },
        ],
    },
    Zone {
        id: "youkai_mountain",
        name: "Youkai Mountain",
        role: ZoneRole::Pvp,
        source: "TH10",
        about: "The tengu patrol it, the kappa tinker in its rivers, and two gods moved in at the top.",
        origin: (52, 36),
        roads: &[
            Road {
                to: "hakurei_shrine",
                gate: (17, 10),
            },
            Road {
                to: "former_hell",
                gate: (11, 13),
            },
        ],
        ground: &[
            "^^^^^^^^^^^^^^^^^^",
            "^^^..=====...^^^^^",
            "^^...=###=.....^^^",
            "^^...==o==......^^",
            "^......,....o....^",
            "^^.....,........~^",
            "^......,,,....~~~^",
            "^^..^^...,..~~~..^",
            "^....^...,,~=~...^",
            "^.o......~~~,....^",
            "^....~~~~~.,,,,,,,",
            "^.~~~~.....,....^^",
            "^^~~....o..,..^^^^",
            "^^^^^^^^^^^,^^^^^^",
        ],
        places: &[
            Place {
                id: "mountain_moriya",
                name: "Sanae Kochiya",
                pos: (7, 3),
                kind: PlaceKind::Person,
                about: "The wind priestess of the Moriya Shrine has a leaflet for you, and then another leaflet.",
            },
            Place {
                id: "mountain_aya",
                name: "Aya Shameimaru",
                pos: (12, 4),
                kind: PlaceKind::Person,
                about: "The reporter already has tomorrow's headline. She only needs you to do it.",
            },
            Place {
                id: "mountain_nitori",
                name: "Nitori Kawashiro",
                pos: (2, 9),
                kind: PlaceKind::Person,
                about: "A kappa engineer, waist-deep in a machine that is waist-deep in the river.",
            },
            Place {
                id: "mountain_patrol",
                name: "Momiji Inubashiri",
                pos: (8, 12),
                kind: PlaceKind::Encounter {
                    scenario: "mountain_patrol",
                },
                about: "The wolf tengu smelled you two bends ago. She will let you up the mountain after a duel, or after three forms.",
            },
        ],
    },
    Zone {
        id: "bamboo_forest",
        name: "Bamboo Forest of the Lost",
        role: ZoneRole::Planned,
        source: "TH08",
        about: "The bamboo grows so fast that yesterday's path is already gone.",
        origin: (70, 101),
        roads: &[
            Road {
                to: "human_village",
                gate: (10, 0),
            },
            Road {
                to: "netherworld",
                gate: (0, 6),
            },
        ],
        ground: &[
            "BBBBBBBBBB,BBBBBBB",
            "BB....B...,..BB.BB",
            "B..o.....B,.....BB",
            "B......B..,..B...B",
            "BB.B...,,,,.....BB",
            "B......,.B....B..B",
            ",,,,,,,,......o..B",
            "B..B...,.........B",
            "B......,...o...B.B",
            "BB..B..,,,,...BBBB",
            "B......B..,.=====B",
            "BB.B......,o=###=B",
            "BBB..B..B....###oB",
            "BBBBBBBBBBBBB##BBB",
        ],
        places: &[
            Place {
                id: "bamboo_guide",
                name: "Fujiwara no Mokou",
                pos: (3, 2),
                kind: PlaceKind::Person,
                about: "She will walk you out of the forest for free. She has the time.",
            },
            Place {
                id: "bamboo_thicket",
                name: "Moonlit thicket",
                pos: (14, 6),
                kind: PlaceKind::Encounter {
                    scenario: "bamboo_forest",
                },
                about: "A hunting party from the mansion got lost in here, and it is in a bad mood.",
            },
            Place {
                id: "eientei_gate",
                name: "Reisen Udongein Inaba",
                pos: (11, 8),
                kind: PlaceKind::Person,
                about: "The gate of Eientei. Its guard has long ears and has already heard you.",
            },
            Place {
                id: "eientei_clinic",
                name: "Eirin Yagokoro",
                pos: (11, 11),
                kind: PlaceKind::Person,
                about: "The pharmacist of Eientei has a bottle for everything, and a look for people who ask what is in it.",
            },
            Place {
                id: "eientei_moon",
                name: "Kaguya Houraisan",
                pos: (16, 12),
                kind: PlaceKind::Person,
                about: "The princess of Eientei watches the moon from her veranda. She is in no hurry, and never has been.",
            },
        ],
    },
    Zone {
        id: "netherworld",
        name: "Netherworld",
        role: ZoneRole::Pve,
        source: "TH07",
        about: "The garden of the dead is quiet, polite, and always a little too cold.",
        origin: (42, 87),
        roads: &[Road {
            to: "bamboo_forest",
            gate: (8, 13),
        }],
        ground: &[
            "^^^^^^^^^^^^^^^^^^",
            "^..T........T...^^",
            "^.....T.o.T......^",
            "^...............T^",
            r#"^.T..."....".....^"#,
            "^.......,......T.^",
            "^..T....,........^",
            "^.......,...T....^",
            r#"^..."...,....."..^"#,
            "^T......,.o......^",
            "^.....==,==.....T^",
            "^^....==,==....^^^",
            "^^^^..==,==..^^^^^",
            "^^^^^^^^,^^^^^^^^^",
        ],
        places: &[
            Place {
                id: "netherworld_tree",
                name: "The great cherry tree",
                pos: (8, 2),
                kind: PlaceKind::Landmark,
                about: "It has never fully bloomed. Everyone here agrees that this is for the best.",
            },
            Place {
                id: "netherworld_steps",
                name: "Youmu Konpaku",
                pos: (10, 9),
                kind: PlaceKind::Person,
                about: "The gardener of Hakugyokurou stands on the last step, with one sword for each kind of answer.",
            },
        ],
    },
    Zone {
        id: "former_hell",
        name: "Former Hell",
        role: ZoneRole::Pve,
        source: "TH11",
        about: "Hell moved out to save money. The oni moved in and opened bars.",
        origin: (34, 56),
        roads: &[Road {
            to: "youkai_mountain",
            gate: (9, 0),
        }],
        ground: &[
            "^^^^^^^^^,^^^^^^^^",
            "^^.......,....^^^^",
            "^..##....,..##..^^",
            "^..##.o..,..##...^",
            "^........,.......^",
            "^~~~~~~~~=~~~~~~~^",
            "^........,..o....^",
            "^.##.....,....##.^",
            "^.##..,,,,,,..##.^",
            "^.....,....,.....^",
            "^..o..,====,.....^",
            "^^....==##==....^^",
            "^^^^..=####=..^^^^",
            "^^^^^^^####^^^^^^^",
        ],
        places: &[
            Place {
                id: "hell_yuugi",
                name: "Yuugi Hoshiguma",
                pos: (6, 3),
                kind: PlaceKind::Encounter {
                    scenario: "former_hell",
                },
                about: "The oni fights with a full cup in one hand. She has not spilled it yet.",
            },
            Place {
                id: "hell_parsee",
                name: "Parsee Mizuhashi",
                pos: (12, 6),
                kind: PlaceKind::Person,
                about: "She keeps the bridge and envies everybody who gets to leave it. You had a nice walk, she supposes.",
            },
            Place {
                id: "hell_satori",
                name: "Satori Komeiji",
                pos: (3, 10),
                kind: PlaceKind::Person,
                about: "She answers before you ask. Yes, that one too.",
            },
        ],
    },
    Zone {
        id: "muenzuka",
        name: "Muenzuka",
        role: ZoneRole::Pve,
        source: "TH09",
        about: "Red spider lilies grow over the graves of those whom nobody remembers. The river begins here.",
        origin: (126, 107),
        roads: &[Road {
            to: "forest_of_magic",
            gate: (10, 0),
        }],
        ground: &[
            "TTTTTTTTTT,TTTTTTT",
            r#"TT..".....,..."TTT"#,
            r#"T.."....",,.".."TT"#,
            r#"T....."..,..."...T"#,
            r#"T."......,......"T"#,
            r#"T...".o..,.."....T"#,
            r#"T........,......"T"#,
            r#"T.".....",,.."...T"#,
            r#"T...."....,......T"#,
            r#"T."...."..,...o..T"#,
            "T.........=......T",
            "~~~~~~~~~~=~~~~~~~",
            "~~~~~~~~~~=~~~~~~~",
            "~~~~~~~~~~~~~~~~~~",
        ],
        places: &[
            Place {
                id: "muenzuka_graves",
                name: "Nameless graves",
                pos: (6, 5),
                kind: PlaceKind::Landmark,
                about: "Round stones without names. Someone has swept them this morning.",
            },
            Place {
                id: "muenzuka_ferry",
                name: "Komachi Onozuka",
                pos: (14, 9),
                kind: PlaceKind::Encounter {
                    scenario: "muenzuka",
                },
                about: "The ferrywoman of the Sanzu River is on a break. The break began in spring.",
            },
        ],
    },
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::scenarios::{all_scenarios, scenario_story};

    #[test]
    fn a_story_duel_is_fought_where_its_step_is() {
        let zone = |scenario| fight_place(scenario).map(|(zone, _)| zone.id);
        assert_eq!(zone("eientei_moon"), Some("bamboo_forest"));
        assert_eq!(zone("netherworld_boss"), Some("netherworld"));
        // A scenario with its own encounter is fought there.
        assert_eq!(
            fight_place("misty_lake").map(|(z, _)| z.id),
            Some("misty_lake")
        );
        assert!(fight_place("nowhere").is_none());
    }

    #[test]
    fn grounds_are_complete() {
        for zone in ZONES {
            let (width, height) = zone.size();
            for y in 0..height {
                assert_eq!(zone.ground[y as usize].len() as i32, width, "{}", zone.id);
                for x in 0..width {
                    let terrain = zone.ground_at(zone.cell((x, y)));
                    assert!(terrain.is_some(), "{} has an unknown symbol", zone.id);
                    assert_eq!(
                        terrain == Some(Terrain::Place),
                        zone.places.iter().any(|p| p.pos == (x, y)),
                        "{} {x},{y}: `o` marks the places",
                        zone.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_player_is_at_one_place_at_most() {
        for zone in ZONES {
            for (i, a) in zone.places.iter().enumerate() {
                for b in &zone.places[i + 1..] {
                    assert!(
                        chebyshev(zone.cell(a.pos), zone.cell(b.pos)) > 2,
                        "{} and {} are too close",
                        a.id,
                        b.id
                    );
                }
            }
        }
    }

    #[test]
    fn roads_lead_both_ways() {
        for zone in ZONES {
            for road in zone.roads {
                let gate = zone.ground_at(zone.cell(road.gate));
                assert!(
                    gate.is_some_and(Terrain::walkable),
                    "{} {}",
                    zone.id,
                    road.to
                );
                let other = find_zone(road.to).unwrap_or_else(|| panic!("no zone {}", road.to));
                assert!(other.leads_to(zone.id), "{} to {}", other.id, zone.id);
            }
        }
    }

    #[test]
    fn places_have_unique_ids() {
        let ids: Vec<_> = ZONES.iter().flat_map(|z| z.places).map(|p| p.id).collect();
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
        let (zone, place) = find_place("mansion_gate").unwrap();
        assert_eq!(
            (zone.id, place.name),
            ("scarlet_devil_mansion", "Hong Meiling")
        );
    }

    #[test]
    fn encounters_name_a_scenario_with_a_story() {
        for zone in ZONES {
            for place in zone.places {
                let PlaceKind::Encounter { scenario } = place.kind else {
                    continue;
                };
                assert_ne!(zone.role, ZoneRole::Hub, "no fights in {}", zone.id);
                // `find_scenario` would silently fall back to the skirmish.
                assert!(
                    all_scenarios().iter().any(|s| s.name == scenario),
                    "{} names the missing scenario {scenario}",
                    place.id
                );
                assert!(scenario_story(scenario).is_some(), "{scenario}");
            }
        }
    }
}
