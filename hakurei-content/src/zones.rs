//! The open world: every zone of Gensokyo as a small map that players walk on.
//!
//! Zones are joined by exits (`docs/design/world-map.md`). This is pure data
//! with the rules to read it. The server decides where a player stands; the
//! client reads the same maps to draw them.

use hakurei_core::world::grid::{Coord, chebyshev, pathfind};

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

/// What covers one cell of a zone. The character is its symbol in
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
    /// `o`: the ground under a place that is not an exit.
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
    /// The way to a linked zone. Players stand on it, not next to it.
    Exit { to: &'static str },
}

/// A named spot in a zone.
pub struct Place {
    /// Unique in the whole world, not only in its zone.
    pub id: &'static str,
    pub name: &'static str,
    pub pos: (i32, i32),
    pub kind: PlaceKind,
    /// One line for a player who stands there.
    pub about: &'static str,
}

impl Place {
    pub fn cell(&self) -> Coord {
        Coord::new(self.pos.0, self.pos.1)
    }
}

/// One region of Gensokyo.
pub struct Zone {
    pub id: &'static str,
    pub name: &'static str,
    pub role: ZoneRole,
    /// Canon source (game that established the region).
    pub source: &'static str,
    /// One line for a player who arrives.
    pub about: &'static str,
    /// Where the zone lies on the map of Gensokyo, in percent from the west
    /// and from the north.
    pub at: (u8, u8),
    /// Adjacent zones (bidirectional travel). Each has an exit in `places`.
    pub links: &'static [&'static str],
    /// The map, one [`Terrain`] symbol for each cell, north row first.
    pub ground: &'static [&'static str],
    pub places: &'static [Place],
}

impl Zone {
    /// Width and height in cells.
    pub fn size(&self) -> (i32, i32) {
        (self.ground[0].len() as i32, self.ground.len() as i32)
    }

    /// What covers a cell, or `None` outside the map.
    pub fn terrain(&self, cell: Coord) -> Option<Terrain> {
        let row = self.ground.get(usize::try_from(cell.y).ok()?)?;
        let symbol = *row.as_bytes().get(usize::try_from(cell.x).ok()?)?;
        Terrain::from_symbol(symbol)
    }

    pub fn walkable(&self, cell: Coord) -> bool {
        self.terrain(cell).is_some_and(Terrain::walkable)
    }

    /// The cells to step on from `from` to `to`, without `from` itself.
    pub fn path(&self, from: Coord, to: Coord) -> Option<Vec<Coord>> {
        let blocked = |cell| !self.walkable(cell);
        pathfind(from, to, u32::MAX, blocked, self.size())
    }

    /// The exit that leads to the zone `to`.
    pub fn exit_to(&self, to: &str) -> Option<&'static Place> {
        self.places
            .iter()
            .find(|p| matches!(p.kind, PlaceKind::Exit { to: t } if t == to))
    }

    /// The place a player on `cell` can use: the exit under them, or anything
    /// else one step away. Places lie far enough apart that there is only one.
    pub fn place_at(&self, cell: Coord) -> Option<&'static Place> {
        self.places.iter().find(|p| {
            let reach = match p.kind {
                PlaceKind::Exit { .. } => 0,
                _ => 1,
            };
            chebyshev(p.cell(), cell) <= reach
        })
    }

    /// Where a player stands whose own cell is not open ground.
    pub fn entrance(&self) -> Coord {
        self.places
            .iter()
            .find(|p| matches!(p.kind, PlaceKind::Exit { .. }))
            .map(Place::cell)
            .expect("every zone has an exit")
    }
}

/// Login/return point (lore §6: crossing the barrier).
pub const ZONE_SHRINE: &str = "hakurei_shrine";

/// Where in the shrine that is: on the path between the torii and the hall.
pub const SHRINE_CELL: Coord = Coord { x: 9, y: 9 };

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

/// Every zone (`lore.md` §2). Descriptions are original writing.
pub const ZONES: &[Zone] = &[
    Zone {
        id: "hakurei_shrine",
        name: "Hakurei Shrine",
        role: ZoneRole::Hub,
        source: "TH01",
        about: "The shrine on the edge of the Great Hakurei Barrier. Every journey starts here, and every defeat ends here.",
        at: (88, 46),
        links: &[
            "human_village",
            "forest_of_magic",
            "misty_lake",
            "youkai_mountain",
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
                id: "hakurei_shrine_to_misty_lake",
                name: "To Misty Lake",
                pos: (7, 0),
                kind: PlaceKind::Exit { to: "misty_lake" },
                about: "The way to Misty Lake.",
            },
            Place {
                id: "hakurei_shrine_to_youkai_mountain",
                name: "To Youkai Mountain",
                pos: (0, 2),
                kind: PlaceKind::Exit {
                    to: "youkai_mountain",
                },
                about: "The way to Youkai Mountain.",
            },
            Place {
                id: "hakurei_shrine_to_human_village",
                name: "To Human Village",
                pos: (0, 6),
                kind: PlaceKind::Exit {
                    to: "human_village",
                },
                about: "The way to Human Village.",
            },
            Place {
                id: "hakurei_shrine_to_forest_of_magic",
                name: "To Forest of Magic",
                pos: (8, 13),
                kind: PlaceKind::Exit {
                    to: "forest_of_magic",
                },
                about: "The way to Forest of Magic.",
            },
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
        at: (50, 52),
        links: &["hakurei_shrine", "bamboo_forest"],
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
                id: "human_village_to_hakurei_shrine",
                name: "To Hakurei Shrine",
                pos: (17, 7),
                kind: PlaceKind::Exit {
                    to: "hakurei_shrine",
                },
                about: "The way to Hakurei Shrine.",
            },
            Place {
                id: "human_village_to_bamboo_forest",
                name: "To Bamboo Forest of the Lost",
                pos: (6, 13),
                kind: PlaceKind::Exit {
                    to: "bamboo_forest",
                },
                about: "The way to Bamboo Forest of the Lost.",
            },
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
        at: (68, 66),
        links: &["hakurei_shrine", "misty_lake", "muenzuka"],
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
                id: "forest_of_magic_to_misty_lake",
                name: "To Misty Lake",
                pos: (6, 0),
                kind: PlaceKind::Exit { to: "misty_lake" },
                about: "The way to Misty Lake.",
            },
            Place {
                id: "forest_of_magic_to_hakurei_shrine",
                name: "To Hakurei Shrine",
                pos: (17, 4),
                kind: PlaceKind::Exit {
                    to: "hakurei_shrine",
                },
                about: "The way to Hakurei Shrine.",
            },
            Place {
                id: "forest_of_magic_to_muenzuka",
                name: "To Muenzuka",
                pos: (10, 13),
                kind: PlaceKind::Exit { to: "muenzuka" },
                about: "The way to Muenzuka.",
            },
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
        at: (64, 31),
        links: &["hakurei_shrine", "forest_of_magic", "scarlet_devil_mansion"],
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
                id: "misty_lake_to_scarlet_devil_mansion",
                name: "To Scarlet Devil Mansion",
                pos: (8, 0),
                kind: PlaceKind::Exit {
                    to: "scarlet_devil_mansion",
                },
                about: "The way to Scarlet Devil Mansion.",
            },
            Place {
                id: "misty_lake_to_hakurei_shrine",
                name: "To Hakurei Shrine",
                pos: (17, 11),
                kind: PlaceKind::Exit {
                    to: "hakurei_shrine",
                },
                about: "The way to Hakurei Shrine.",
            },
            Place {
                id: "misty_lake_to_forest_of_magic",
                name: "To Forest of Magic",
                pos: (6, 13),
                kind: PlaceKind::Exit {
                    to: "forest_of_magic",
                },
                about: "The way to Forest of Magic.",
            },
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
        at: (57, 5),
        links: &["misty_lake"],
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
                id: "scarlet_devil_mansion_to_misty_lake",
                name: "To Misty Lake",
                pos: (8, 13),
                kind: PlaceKind::Exit { to: "misty_lake" },
                about: "The way to Misty Lake.",
            },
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
        at: (24, 14),
        links: &["hakurei_shrine", "former_hell"],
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
            "^^~~.......,..^^^^",
            "^^^^^^^^^^^,^^^^^^",
        ],
        places: &[
            Place {
                id: "youkai_mountain_to_hakurei_shrine",
                name: "To Hakurei Shrine",
                pos: (17, 10),
                kind: PlaceKind::Exit {
                    to: "hakurei_shrine",
                },
                about: "The way to Hakurei Shrine.",
            },
            Place {
                id: "youkai_mountain_to_former_hell",
                name: "To Former Hell",
                pos: (11, 13),
                kind: PlaceKind::Exit { to: "former_hell" },
                about: "The way to Former Hell.",
            },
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
        ],
    },
    Zone {
        id: "bamboo_forest",
        name: "Bamboo Forest of the Lost",
        role: ZoneRole::Planned,
        source: "TH08",
        about: "The bamboo grows so fast that yesterday's path is already gone.",
        at: (38, 78),
        links: &["human_village", "netherworld"],
        ground: &[
            "BBBBBBBBBB,BBBBBBB",
            "BB....B...,..BB.BB",
            "B..o.....B,.....BB",
            "B......B..,..B...B",
            "BB.B...,,,,.....BB",
            "B......,.B....B..B",
            ",,,,,,,,......o..B",
            "B..B...,.........B",
            "B......,...B...B.B",
            "BB..B..,,,,...BBBB",
            "B......B..,.=====B",
            "BB.B......,,=###=B",
            "BBB..B..B...=###=B",
            "BBBBBBBBBBBBB##BBB",
        ],
        places: &[
            Place {
                id: "bamboo_forest_to_human_village",
                name: "To Human Village",
                pos: (10, 0),
                kind: PlaceKind::Exit {
                    to: "human_village",
                },
                about: "The way to Human Village.",
            },
            Place {
                id: "bamboo_forest_to_netherworld",
                name: "To Netherworld",
                pos: (0, 6),
                kind: PlaceKind::Exit { to: "netherworld" },
                about: "The way to Netherworld.",
            },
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
        ],
    },
    Zone {
        id: "netherworld",
        name: "Netherworld",
        role: ZoneRole::Planned,
        source: "TH07",
        about: "The garden of the dead is quiet, polite, and always a little too cold.",
        at: (16, 64),
        links: &["bamboo_forest"],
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
                id: "netherworld_to_bamboo_forest",
                name: "To Bamboo Forest of the Lost",
                pos: (8, 13),
                kind: PlaceKind::Exit {
                    to: "bamboo_forest",
                },
                about: "The way to Bamboo Forest of the Lost.",
            },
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
        role: ZoneRole::Planned,
        source: "TH11",
        about: "Hell moved out to save money. The oni moved in and opened bars.",
        at: (10, 34),
        links: &["youkai_mountain"],
        ground: &[
            "^^^^^^^^^,^^^^^^^^",
            "^^.......,....^^^^",
            "^..##....,..##..^^",
            "^..##.o..,..##...^",
            "^........,.......^",
            "^~~~~~~~~=~~~~~~~^",
            "^........,.......^",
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
                id: "former_hell_to_youkai_mountain",
                name: "To Youkai Mountain",
                pos: (9, 0),
                kind: PlaceKind::Exit {
                    to: "youkai_mountain",
                },
                about: "The way to Youkai Mountain.",
            },
            Place {
                id: "hell_yuugi",
                name: "Yuugi Hoshiguma",
                pos: (6, 3),
                kind: PlaceKind::Person,
                about: "The oni fights with a full cup in one hand. She has not spilled it yet.",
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
        role: ZoneRole::Planned,
        source: "TH09",
        about: "Red spider lilies grow over the graves of those whom nobody remembers. The river begins here.",
        at: (82, 84),
        links: &["forest_of_magic"],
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
                id: "muenzuka_to_forest_of_magic",
                name: "To Forest of Magic",
                pos: (10, 0),
                kind: PlaceKind::Exit {
                    to: "forest_of_magic",
                },
                about: "The way to Forest of Magic.",
            },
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
                kind: PlaceKind::Person,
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
    fn maps_are_complete() {
        for zone in ZONES {
            let (width, height) = zone.size();
            for y in 0..height {
                assert_eq!(zone.ground[y as usize].len() as i32, width, "{}", zone.id);
                for x in 0..width {
                    let cell = Coord::new(x, y);
                    let terrain = zone.terrain(cell);
                    assert!(terrain.is_some(), "{} has an unknown symbol", zone.id);
                    let edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                    let place = zone.places.iter().find(|p| p.cell() == cell);
                    let exit = place.is_some_and(|p| matches!(p.kind, PlaceKind::Exit { .. }));
                    assert_eq!(
                        edge && zone.walkable(cell),
                        exit,
                        "{} {cell:?}: exits, and only exits, are open at the edge",
                        zone.id
                    );
                    assert_eq!(
                        terrain == Some(Terrain::Place),
                        place.is_some() && !exit,
                        "{} {cell:?}: `o` marks the other places",
                        zone.id
                    );
                }
            }
        }
    }

    #[test]
    fn every_open_cell_and_place_can_be_reached() {
        for zone in ZONES {
            let (width, height) = zone.size();
            let from = zone.entrance();
            for y in 0..height {
                for x in 0..width {
                    let cell = Coord::new(x, y);
                    assert!(
                        !zone.walkable(cell) || zone.path(from, cell).is_some(),
                        "{} {cell:?} is cut off",
                        zone.id
                    );
                }
            }
            for place in zone.places {
                let near = |dx, dy| Coord::new(place.pos.0 + dx, place.pos.1 + dy);
                let reached = (-1..=1)
                    .flat_map(|dx| (-1..=1).map(move |dy| near(dx, dy)))
                    .any(|c| {
                        zone.walkable(c) && zone.place_at(c).is_some_and(|p| p.id == place.id)
                    });
                assert!(reached, "nobody can stand at {}", place.id);
            }
        }
    }

    #[test]
    fn a_player_is_at_one_place_at_most() {
        for zone in ZONES {
            for (i, a) in zone.places.iter().enumerate() {
                for b in &zone.places[i + 1..] {
                    assert!(
                        chebyshev(a.cell(), b.cell()) > 2,
                        "{} and {} are too close",
                        a.id,
                        b.id
                    );
                }
            }
        }
    }

    #[test]
    fn exits_match_the_links_both_ways() {
        for zone in ZONES {
            let exits: Vec<_> = zone
                .places
                .iter()
                .filter_map(|p| match p.kind {
                    PlaceKind::Exit { to } => Some(to),
                    _ => None,
                })
                .collect();
            assert_eq!(exits.len(), zone.links.len(), "{}", zone.id);
            for link in zone.links {
                assert!(exits.contains(link), "{} has no exit to {link}", zone.id);
                let other = find_zone(link).unwrap_or_else(|| panic!("no zone {link}"));
                assert!(
                    other.links.contains(&zone.id),
                    "{link} does not lead back to {}",
                    zone.id
                );
            }
        }
    }

    #[test]
    fn every_zone_can_be_reached_from_the_shrine() {
        let mut seen = HashSet::from([ZONE_SHRINE]);
        let mut todo = vec![ZONE_SHRINE];
        while let Some(zone) = todo.pop().and_then(find_zone) {
            todo.extend(zone.links.iter().filter(|link| seen.insert(link)));
        }
        assert_eq!(seen.len(), ZONES.len());
        assert!(find_zone(ZONE_SHRINE).unwrap().walkable(SHRINE_CELL));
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
