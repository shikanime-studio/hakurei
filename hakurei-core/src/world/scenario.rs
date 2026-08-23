//! Scenario definitions (issue #35): parameterized encounter seeding for the
//! PvM axis (gdd.md item 6, zones in `lore.md` §2). A scenario is pure data —
//! map size + entity spawns — applied to a fresh `World`. The server picks one
//! by name at boot (`HAKUREI_SCENARIO`) and `Reset` re-seeds the same one.

use crate::world::character::{CIRNO, MARISA, REIMU, REMILIA};
use crate::world::types::{FactionId, World};
use crate::world::{Coord, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN};

/// One planned spawn. `hp_override` scales boss-grade entities (None = class
/// default 100).
pub struct Spawn {
    pub id: EntityId,
    pub class: crate::world::character::ClassId,
    pub faction: FactionId,
    pub pos: (i32, i32),
    pub hp_override: Option<u32>,
}

use crate::world::types::EntityId;

/// A named encounter definition.
pub struct Scenario {
    /// Stable lookup name (env value, lowercase snake case).
    pub name: &'static str,
    /// Human-readable description for logs.
    pub description: &'static str,
    pub width: u32,
    pub height: u32,
    pub spawns: Vec<Spawn>,
}

/// The default 2v2 skirmish — byte-for-byte parity with the historical
/// hardcoded `seed_world`.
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

/// Misty Lake (TH06; lore.md §2 "early PvM ice locale; fairy mobs"): a wider
/// lakefront map; the party faces three ice mobs holding the far shore.
pub fn misty_lake() -> Scenario {
    Scenario {
        name: "misty_lake",
        description: "PvM intro: Hakurei + Forest of Magic vs three Misty Lake Cirnos",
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
            Spawn {
                id: 4,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (9, 8),
                hp_override: None,
            },
        ],
    }
}

/// Scarlet Devil Mansion gate (TH06; lore.md §2 "first real dungeon"):
/// Remilia Scarlet holds the hall — the canon boss with her lifesteal kit.
pub fn scarlet_devil_mansion() -> Scenario {
    Scenario {
        name: "scarlet_devil_mansion",
        description: "Dungeon gate: Hakurei + Forest of Magic vs the boosted gatekeeper",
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
                faction: FACTION_MOUNTAIN,
                pos: (4, 1),
                hp_override: Some(300),
            },
        ],
    }
}

/// Registry: every shippable scenario, in roster order.
pub fn all() -> Vec<Scenario> {
    vec![skirmish(), misty_lake(), scarlet_devil_mansion()]
}

/// Look up a scenario by its stable name (case-insensitive). Falls back to
/// `skirmish` on an unknown name so a bad env var can never brick boot.
pub fn find(name: &str) -> Scenario {
    let wanted = name.trim().to_ascii_lowercase();
    all()
        .into_iter()
        .find(|s| s.name == wanted)
        .unwrap_or_else(skirmish)
}

impl Scenario {
    /// Apply this scenario to a fresh `World`, validating seed integrity:
    /// every spawn in bounds, no duplicate cells or ids, at least two
    /// factions. Returns `Err` with a human reason otherwise — a broken
    /// scenario must fail loudly at boot, not silently misbehave in battle.
    pub fn build(&self) -> Result<World, String> {
        let mut world = World::new(self.width as i32, self.height as i32);
        let mut seen_cells = std::collections::HashSet::new();
        let mut seen_ids = std::collections::HashSet::new();
        for s in &self.spawns {
            let cell = Coord::new(s.pos.0, s.pos.1);
            if !crate::world::in_bounds(cell, (self.width as i32, self.height as i32)) {
                return Err(format!(
                    "scenario {}: entity {} out of bounds at {:?}",
                    self.name, s.id, s.pos
                ));
            }
            if !seen_ids.insert(s.id) {
                return Err(format!(
                    "scenario {}: duplicate entity id {}",
                    self.name, s.id
                ));
            }
            if !seen_cells.insert((s.pos.0, s.pos.1)) {
                return Err(format!(
                    "scenario {}: duplicate spawn cell {:?}",
                    self.name, s.pos
                ));
            }
            let e = world.spawn_entity(s.id, s.class, s.faction, cell);
            if let Some(hp) = s.hp_override {
                e.max_hp = hp;
                e.hp = hp;
            }
        }
        let factions: std::collections::HashSet<_> =
            self.spawns.iter().map(|s| s.faction).collect();
        if factions.len() < 2 {
            return Err(format!(
                "scenario {}: needs at least two factions, found {}",
                self.name,
                factions.len()
            ));
        }
        Ok(world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every registered scenario must be seed-valid (issue #35 criterion).
    #[test]
    fn all_registered_scenarios_are_seed_valid() {
        for s in all() {
            s.build()
                .unwrap_or_else(|e| panic!("scenario {} invalid: {e}", s.name));
        }
    }

    /// The skirmish scenario must reproduce the historical hardcoded seed
    /// exactly (parity criterion).
    #[test]
    fn skirmish_matches_historical_hardcoded_seed() {
        let w = skirmish().build().expect("valid");
        assert_eq!(w.entities.len(), 4);
        assert_eq!(w.entities[&0].class, REIMU);
        assert_eq!(w.entities[&0].pos, Coord::new(0, 0));
        assert_eq!(w.entities[&1].class, MARISA);
        assert_eq!(w.entities[&1].pos, Coord::new(1, 1));
        assert_eq!(w.entities[&2].class, CIRNO);
        assert_eq!(w.entities[&2].pos, Coord::new(8, 8));
        assert_eq!(w.entities[&3].class, CIRNO);
        assert_eq!(w.entities[&3].pos, Coord::new(7, 9));
        // No boss overrides leaked into the base scenario.
        assert!(w.entities.values().all(|e| e.max_hp == 100));
    }

    /// Boss override lands on the right entity only.
    #[test]
    fn boss_scenario_applies_hp_override_to_boss_only() {
        let w = scarlet_devil_mansion().build().expect("valid");
        assert_eq!(w.entities[&2].max_hp, 300, "boss gets the override");
        assert_eq!(w.entities[&0].max_hp, 100, "players keep class default");
        assert_eq!(w.entities[&1].max_hp, 100);
    }

    /// Unknown names fall back to skirmish (bad env var must not brick boot).
    #[test]
    fn unknown_name_falls_back_to_skirmish() {
        assert_eq!(find("does_not_exist").name, "skirmish");
        assert_eq!(find("MISTY_LAKE").name, "misty_lake");
    }

    /// Duplicate spawn cells are rejected loudly.
    #[test]
    fn duplicate_spawn_cell_rejected() {
        let mut s = skirmish();
        s.spawns[1].pos = s.spawns[0].pos;
        assert!(s.build().is_err());
    }
}
