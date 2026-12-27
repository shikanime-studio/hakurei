//! Scenario schema (issue #35): an encounter as pure data, a map size plus the
//! entities on it, applied to a fresh `World`. The scenarios themselves live in
//! `hakurei_content::scenarios`.

use crate::world::Coord;
use crate::world::types::{EntityId, FactionId, World};

/// One planned spawn. `hp_override` scales boss-grade entities (None = class
/// default 100).
pub struct Spawn {
    pub id: EntityId,
    pub class: crate::world::character::ClassId,
    pub faction: FactionId,
    pub pos: (i32, i32),
    pub hp_override: Option<u32>,
}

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
    use crate::world::{CIRNO, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU};

    fn duel() -> Scenario {
        let spawn = |id, class, faction, pos, hp_override| Spawn {
            id,
            class,
            faction,
            pos,
            hp_override,
        };
        Scenario {
            name: "duel",
            description: "one against one",
            width: 6,
            height: 6,
            spawns: vec![
                spawn(0, REIMU, FACTION_HAKUREI, (0, 0), None),
                spawn(1, CIRNO, FACTION_MOUNTAIN, (5, 5), Some(220)),
            ],
        }
    }

    #[test]
    fn hp_override_applies_to_its_spawn_only() {
        let w = duel().build().expect("valid");
        assert_eq!(w.entities[&1].max_hp, 220);
        assert_eq!(w.entities[&0].max_hp, 100);
    }

    #[test]
    fn broken_seeds_are_rejected() {
        let mut same_cell = duel();
        same_cell.spawns[1].pos = (0, 0);
        assert!(same_cell.build().is_err());

        let mut same_id = duel();
        same_id.spawns[1].id = 0;
        assert!(same_id.build().is_err());

        let mut outside = duel();
        outside.spawns[1].pos = (6, 0);
        assert!(outside.build().is_err());

        let mut one_side = duel();
        one_side.spawns[1].faction = FACTION_HAKUREI;
        assert!(one_side.build().is_err());
    }
}
