//! Encounter scenarios + the Gensokyo overworld zone graph (#77, #78).
//!
//! Scenarios are pure data applied to a fresh `World` via `Scenario::build`
//! (seed validation lives with the type in core). The zone graph is the canon
//! map (`lore.md` §2): adjacency + role per region, consumed by open-world
//! travel.

use hakurei_core::world::scenario::{Scenario, Spawn};
use hakurei_core::world::{
    CIRNO, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, FACTION_SDM, MARISA, REIMU, REMILIA,
};

/// The default 2v2 skirmish — parity with the historical hardcoded seed.
pub fn skirmish() -> Scenario {
    Scenario {
        name: "skirmish",
        description: "2v2: Hakurei + Forest of Magic vs two Youkai Mountain Cirnos",
        width: 10,
        height: 10,
        spawns: vec![
            Spawn {
                id: 0,
                class: REIMU,
                faction: FACTION_HAKUREI,
                pos: (0, 0),
                hp_override: None,
            },
            Spawn {
                id: 1,
                class: MARISA,
                faction: FACTION_FOREST,
                pos: (1, 1),
                hp_override: None,
            },
            Spawn {
                id: 2,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (8, 8),
                hp_override: None,
            },
            Spawn {
                id: 3,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (7, 9),
                hp_override: None,
            },
        ],
    }
}

/// Misty Lake (TH06; lore.md §2 "early PvM ice locale; fairy mobs").
/// Post-#70 balance: 2v2.
pub fn misty_lake() -> Scenario {
    Scenario {
        name: "misty_lake",
        description: "PvM intro: Hakurei + Forest of Magic vs two Misty Lake Cirnos",
        width: 12,
        height: 10,
        spawns: vec![
            Spawn {
                id: 0,
                class: REIMU,
                faction: FACTION_HAKUREI,
                pos: (1, 4),
                hp_override: None,
            },
            Spawn {
                id: 1,
                class: MARISA,
                faction: FACTION_FOREST,
                pos: (1, 5),
                hp_override: None,
            },
            Spawn {
                id: 2,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (9, 2),
                hp_override: None,
            },
            Spawn {
                id: 3,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (10, 5),
                hp_override: None,
            },
        ],
    }
}

/// Bamboo Forest of the Lost (zone graph "Planned" link; #74 difficulty
/// spread): the first 2v3 — an SDM hunting party works the forest edge.
/// Remilia's drain punishes overextension while twin Cirnos freeze-lock.
pub fn bamboo_forest() -> Scenario {
    Scenario {
        name: "bamboo_forest",
        description: "Hard PvM: Hakurei + Forest vs Remilia's elite pair (2v2 bulk)",
        width: 14,
        height: 12,
        spawns: vec![
            // BOSS PAIR (#74): even action economy, enemy bulk edge — trades,
            // not tempo, decide these fights.
            Spawn {
                id: 0,
                class: REIMU,
                faction: FACTION_HAKUREI,
                pos: (0, 6),
                hp_override: None,
            },
            Spawn {
                id: 1,
                class: MARISA,
                faction: FACTION_FOREST,
                pos: (0, 7),
                hp_override: None,
            },
            Spawn {
                id: 2,
                class: REMILIA,
                faction: FACTION_SDM,
                pos: (6, 4),
                hp_override: Some(150),
            },
            Spawn {
                id: 3,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (7, 8),
                hp_override: None,
            },
        ],
    }
}

/// Scarlet Devil Mansion gate (TH06; lore.md §2 "first real dungeon"):
/// Remilia holds the hall with an ice-fairy gate guard. #342 balance: the
/// lone 220-HP boss was a 2v1 walkthrough (100% player wins, the EASIEST
/// named scenario against intent) — the gate pair restores even action
/// economy, matching the content intent that the marquee raid is the
/// hardest named encounter.
pub fn scarlet_devil_mansion() -> Scenario {
    Scenario {
        name: "scarlet_devil_mansion",
        description: "Dungeon gate: Hakurei + Forest of Magic vs the boosted gatekeeper and her fairy guard",
        width: 10,
        height: 12,
        spawns: vec![
            Spawn {
                id: 0,
                class: REIMU,
                faction: FACTION_HAKUREI,
                pos: (4, 10),
                hp_override: None,
            },
            Spawn {
                id: 1,
                class: MARISA,
                faction: FACTION_FOREST,
                pos: (5, 10),
                hp_override: None,
            },
            Spawn {
                id: 2,
                class: REMILIA,
                faction: FACTION_SDM,
                pos: (4, 1),
                hp_override: Some(220),
            },
            // #342 gate guard: fairy screen in front of the boss hall —
            // freezes the approach so Remilia can no longer be kited 1v2.
            Spawn {
                id: 3,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (5, 3),
                hp_override: None,
            },
        ],
    }
}

/// Registry: every shippable scenario, in roster order.
pub fn all_scenarios() -> Vec<Scenario> {
    vec![
        skirmish(),
        misty_lake(),
        scarlet_devil_mansion(),
        bamboo_forest(),
        crate::meiling::sdm_front_garden(),
        crate::netherworld::netherworld_steps(),
        crate::netherworld::netherworld_boss(),
    ]
}

/// Look up a scenario by stable name (case-insensitive); falls back to
/// `skirmish` so a bad env var can never brick boot.
pub fn find_scenario(name: &str) -> Scenario {
    let wanted = name.trim().to_ascii_lowercase();
    all_scenarios()
        .into_iter()
        .find(|s| s.name == wanted)
        .unwrap_or_else(skirmish)
}

/// Story beat for a scenario, shown when the battle engages (intro) and when
/// it resolves (epilogue): `(intro, epilogue)`. Original writing in Touhou's
/// spirit — no verbatim ZUN text (licensing).
pub fn scenario_story(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "skirmish" => (
            "A skirmish in the Forest of Magic — two intruders, two guardians. No one leaves until the barrier settles.",
            "The forest exhales. The incident is recorded at the shrine.",
        ),
        "misty_lake" => (
            "Mist rolls off the lake at dusk, and something in the mist is not a fairy. Youkai Mountain's scouts are here.",
            "The mist thins. The lake keeps its secret — for now.",
        ),
        "scarlet_devil_mansion" => (
            "The mansion gates creak open at midnight. Something wearing a red dress waits in the foyer.",
            "Dawn finds the mansion quiet again. The ledger at the shrine grows by one line.",
        ),
        "bamboo_forest" => (
            "The bamboo forest of the lost — paths that loop, voices that are not yours.",
            "You find the path out. The forest forgets you already.",
        ),
        "sdm_front_garden" => (
            "The gatekeeper stretches, cracks her knuckles, and bows. Somewhere behind her, a clock strikes teatime.",
            "The gate stands open. Its keeper waves you through and goes back to her nap.",
        ),
        "netherworld_steps" => (
            "Petals drift up the endless stairs. Halfway along them, someone is sweeping with one hand on her sword.",
            "The sweeping starts again behind you, a little faster than before.",
        ),
        "netherworld_boss" => (
            "Lanterns sway under a cherry tree that never blooms. Its mistress has saved you a seat.",
            "The lanterns burn low. The mistress of the tree asks whether you will stay for supper.",
        ),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Overworld zone graph (#78 data layer — canon regions from lore.md §2)
// ---------------------------------------------------------------------------

/// Role a region plays in the open world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneRole {
    /// Safe hub: login/return point, no combat.
    Hub,
    /// PvE locale: encounters available.
    Pve,
    /// Faction-contested territory.
    Pvp,
    /// Canon region whose chapter hasn't shipped yet (travelable, no combat).
    Planned,
}

/// One region of Gensokyo. `encounter` names the scenario to instance when a
/// battle starts here (None for hubs).
pub struct Zone {
    pub id: &'static str,
    pub name: &'static str,
    pub role: ZoneRole,
    /// Canon source (game that established the region).
    pub source: &'static str,
    /// Adjacent zones (bidirectional travel).
    pub links: &'static [&'static str],
    pub encounter: Option<&'static str>,
}

/// The Gensokyo overworld: canon adjacency, TH01→TH15 spine
/// (`lore.md` §2). Shrine is the hub everything hangs from.
pub const ZONES: &[Zone] = &[
    Zone {
        id: "hakurei_shrine",
        name: "Hakurei Shrine",
        role: ZoneRole::Hub,
        source: "TH01",
        links: &[
            "human_village",
            "forest_of_magic",
            "misty_lake",
            "youkai_mountain",
        ],
        encounter: None,
    },
    Zone {
        id: "human_village",
        name: "Human Village",
        role: ZoneRole::Hub,
        source: "TH13",
        links: &["hakurei_shrine", "bamboo_forest"],
        encounter: None,
    },
    Zone {
        id: "forest_of_magic",
        name: "Forest of Magic",
        role: ZoneRole::Pvp,
        source: "stable-canon",
        links: &["hakurei_shrine", "misty_lake"],
        encounter: Some("skirmish"),
    },
    Zone {
        id: "misty_lake",
        name: "Misty Lake",
        role: ZoneRole::Pve,
        source: "TH06",
        links: &["hakurei_shrine", "forest_of_magic", "scarlet_devil_mansion"],
        encounter: Some("misty_lake"),
    },
    Zone {
        id: "scarlet_devil_mansion",
        name: "Scarlet Devil Mansion",
        role: ZoneRole::Pve,
        source: "TH06",
        links: &["misty_lake"],
        encounter: Some("scarlet_devil_mansion"),
    },
    Zone {
        id: "youkai_mountain",
        name: "Youkai Mountain",
        role: ZoneRole::Pvp,
        source: "TH10",
        links: &["hakurei_shrine", "former_hell"],
        encounter: None,
    },
    Zone {
        id: "bamboo_forest",
        name: "Bamboo Forest of the Lost",
        role: ZoneRole::Planned,
        source: "TH08",
        links: &["human_village", "netherworld"],
        encounter: None,
    },
    Zone {
        id: "netherworld",
        name: "Netherworld",
        role: ZoneRole::Planned,
        source: "TH07",
        links: &["bamboo_forest"],
        encounter: None,
    },
    Zone {
        id: "former_hell",
        name: "Former Hell",
        role: ZoneRole::Planned,
        source: "TH11",
        links: &["youkai_mountain"],
        encounter: None,
    },
];

/// Login/return point (lore §6: crossing the barrier). Canonical id for
/// Hakurei Shrine — matches `ZONES[0]`.
pub const ZONE_SHRINE: &str = "hakurei_shrine";

/// Look up a zone by id.
pub fn find_zone(id: &str) -> Option<&'static Zone> {
    ZONES.iter().find(|z| z.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scenario_is_seed_valid() {
        for s in all_scenarios() {
            s.build()
                .unwrap_or_else(|e| panic!("scenario {} invalid: {e}", s.name));
        }
    }

    #[test]
    fn skirmish_matches_historical_seed() {
        let w = skirmish().build().expect("valid");
        assert_eq!(w.entities.len(), 4);
        assert_eq!(w.entities[&0].pos.x, 0);
        assert_eq!(w.entities[&3].pos.x, 7);
        assert!(w.entities.values().all(|e| e.max_hp == 100));
    }

    #[test]
    fn boss_override_applies_to_boss_only() {
        let w = scarlet_devil_mansion().build().expect("valid");
        assert_eq!(w.entities[&2].max_hp, 220);
        assert_eq!(w.entities[&0].max_hp, 100);
    }

    #[test]
    fn unknown_scenario_falls_back() {
        assert_eq!(find_scenario("nope").name, "skirmish");
        assert_eq!(find_scenario("MISTY_LAKE").name, "misty_lake");
    }

    #[test]
    fn duplicate_spawn_cell_rejected() {
        let mut s = skirmish();
        s.spawns[1].pos = s.spawns[0].pos;
        assert!(s.build().is_err());
    }

    #[test]
    fn zone_graph_is_consistent() {
        // Every link is bidirectional and resolves to a real zone.
        for z in ZONES {
            for l in z.links {
                let other =
                    find_zone(l).unwrap_or_else(|| panic!("zone {} links to missing {}", z.id, l));
                assert!(
                    other.links.contains(&z.id),
                    "{} -> {} not bidirectional",
                    z.id,
                    l
                );
            }
            if let Some(enc) = z.encounter {
                find_scenario(enc).name;
                assert_ne!(find_scenario(enc).name, "__missing__");
                assert!(
                    all_scenarios().iter().any(|s| s.name == enc),
                    "zone {} references missing encounter {}",
                    z.id,
                    enc
                );
            } else if z.role == ZoneRole::Pve {
                panic!("pve zone {} has no encounter", z.id);
            }
        }
        // The login hub exists.
        assert!(find_zone("hakurei_shrine").is_some());
    }

    #[test]
    fn zone_encounters_have_story() {
        // Every zone encounter has a story beat, so a new zone cannot
        // silently miss its intro/epilogue.
        for z in ZONES {
            if let Some(enc) = z.encounter {
                assert!(
                    scenario_story(enc).is_some(),
                    "zone {} encounter {} has no story beat",
                    z.id,
                    enc
                );
            }
        }
    }

    #[test]
    fn zone_encounters_resolve() {
        // Every referenced encounter exists in the registry (the fallback
        // would silently rename it to skirmish, so check membership).
        for z in ZONES {
            if let Some(enc) = z.encounter {
                assert!(
                    all_scenarios().iter().any(|s| s.name == enc),
                    "zone {} references missing encounter {}",
                    z.id,
                    enc
                );
            }
        }
    }
}
