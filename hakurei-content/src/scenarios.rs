//! Encounter scenarios (#77).
//!
//! Scenarios are pure data applied to a fresh `World` via `Scenario::build`
//! (seed validation lives with the type in core). `zones` says where in
//! Gensokyo each one is fought.

use hakurei_core::world::scenario::{Scenario, Spawn};
use hakurei_core::world::{
    CIRNO, FACTION_FOREST, FACTION_HAKUREI, FACTION_SDM, FACTION_UNALIGNED, MARISA, REIMU, REMILIA,
};

/// The default 2v2 skirmish — parity with the historical hardcoded seed.
pub fn skirmish() -> Scenario {
    Scenario {
        name: "skirmish",
        description: "2v2: Hakurei + Forest of Magic vs two ice fairies",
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
                faction: FACTION_UNALIGNED,
                pos: (8, 8),
                hp_override: None,
            },
            Spawn {
                id: 3,
                class: CIRNO,
                faction: FACTION_UNALIGNED,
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
                faction: FACTION_UNALIGNED,
                pos: (9, 2),
                hp_override: None,
            },
            Spawn {
                id: 3,
                class: CIRNO,
                faction: FACTION_UNALIGNED,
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
                faction: FACTION_SDM,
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
                faction: FACTION_SDM,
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
        crate::eientei::bamboo_fire(),
        crate::eientei::eientei_gate(),
        crate::eientei::eientei_moon(),
        crate::residents::mountain_patrol(),
        crate::residents::former_hell(),
        crate::residents::muenzuka(),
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
            "Mist rolls off the lake at dusk, and something in the mist is colder than the water. The fairies of the lake want it to themselves.",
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
        "bamboo_fire" => (
            "Firelight moves between the stalks. Whoever is burning seems to be enjoying the company.",
            "The fire goes out with a sigh, and somebody lies down in the moss.",
        ),
        "eientei_gate" => (
            "A pair of long ears turns towards you before you have said a word. Somewhere in the grass, somebody giggles.",
            "The gate stands open. The grass around it is mostly holes.",
        ),
        "eientei_moon" => (
            "The moon hangs over the veranda as if it had been asked to stay.",
            "The moon moves on. So, a little later, does everyone else.",
        ),
        "mountain_patrol" => (
            "A wolf tengu and a kappa look up from a very long game of shogi. Visitors need a permit, and neither of them has seen yours.",
            "The patrol lets you pass, on one condition: nobody is to touch the board.",
        ),
        "former_hell" => (
            "The street goes quiet, then very loud. An oni sets down her bottle, keeps her cup, and asks who is first.",
            "The oni laughs until the lanterns shake, and pours you a drink. She has still not spilled a drop.",
        ),
        "muenzuka" => (
            "The ferrywoman opens one eye among the spider lilies. The river is as wide as she says it is, and so is the field.",
            "She lies back down in the flowers. Your turn on the ferry, she says, is a long way off yet.",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enemies_fight_on_one_side() {
        use hakurei_core::world::character::{is_hostile, is_player_faction};
        for scenario in all_scenarios() {
            let foes: Vec<_> = scenario
                .spawns
                .iter()
                .map(|s| s.faction)
                .filter(|f| !is_player_faction(*f))
                .collect();
            for &foe in &foes {
                assert!(!is_hostile(foes[0], foe), "{}", scenario.name);
            }
        }
    }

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
}
