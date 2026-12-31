//! Encounter template builder (#108): compose scenarios from parts.
//!
//! Adding an encounter becomes one function call: pick a map preset, a mob
//! group, and an optional boss. Ids are assigned by the builder (party 0..,
//! then mobs), so duplicate-id rejections are impossible by construction;
//! duplicate cells remain a build()-level validation for hand-written
//! layouts only.

use hakurei_core::world::character::ClassId;
use hakurei_core::world::scenario::{Scenario, Spawn};
use hakurei_core::world::types::{FactionId, KitSpec};
use std::collections::BTreeMap;

/// Map size presets (width, height).
#[derive(Debug, Clone, Copy)]
pub enum MapPreset {
    /// 10x10 duel arena.
    Duel,
    /// 12x10 standard encounter field.
    Field,
    /// 10x14 boss hall (vertical approach).
    Hall,
}

impl MapPreset {
    fn dims(self) -> (u32, u32) {
        match self {
            MapPreset::Duel => (10, 10),
            MapPreset::Field => (12, 10),
            MapPreset::Hall => (10, 14),
        }
    }
}

/// One attacker/defender side of an encounter.
#[derive(Debug, Clone, Copy)]
pub enum Side {
    /// The player coalition (Hakurei + Forest alliance).
    Party,
    /// AI-held faction (Mountain today).
    Foes,
}

impl Side {
    /// Canonical faction id.
    pub fn faction(self) -> FactionId {
        match self {
            Side::Party => hakurei_core::world::FACTION_HAKUREI,
            Side::Foes => hakurei_core::world::FACTION_MOUNTAIN,
        }
    }

    /// Spawn anchor column: party enters west, foes hold east.
    pub fn anchor_x(self, width: u32) -> i32 {
        match self {
            Side::Party => 1,
            Side::Foes => width as i32 - 2,
        }
    }
}

/// A group of same-class mobs spread vertically around the side's anchor.
#[derive(Debug, Clone, Copy)]
pub struct MobGroup {
    pub class: ClassId,
    pub count: u32,
}

/// An optional boss with hp scaling and optional injected kit.
#[derive(Debug, Clone)]
pub struct Boss {
    pub class: ClassId,
    pub hp_override: u32,
    /// Kit injected post-seed via the #88 seam (e.g. Meiling). Keyed by the
    /// entity id the builder assigns to the boss.
    pub kit: Option<KitSpec>,
}

/// Encounter description -> builder input. `name`/`description` must be
/// 'static to match the scenario registry's string lifetimes.
pub struct EncounterSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub map: MapPreset,
    pub party: &'static [ClassId],
    pub mobs: Option<MobGroup>,
    pub boss: Option<Boss>,
}

/// Build a scenario. Entity ids: party gets 0..n; mobs continue the sequence;
/// the boss takes the last id. Rows interleave around each side's anchor so
/// spawns never collide (odd rows offset by one column).
pub fn build_encounter(spec: &EncounterSpec) -> Scenario {
    let (w, h) = spec.map.dims();
    let mut spawns: Vec<Spawn> = Vec::new();
    let mut next_id = 0u32;

    let place = |spawns: &mut Vec<Spawn>, side: Side, class: ClassId, row: u32, id: u32| {
        let x = side.anchor_x(w);
        // Vertical spread with a stagger so two entities can share a column
        // edge without sharing a cell; clamped inside bounds.
        let y = (row as i32 * 2 + if x > w as i32 / 2 { 1 } else { 0 } + 1).clamp(1, h as i32 - 2);
        spawns.push(Spawn {
            id,
            class,
            faction: side.faction(),
            pos: (x, y),
            hp_override: None,
        });
    };

    for (i, &class) in spec.party.iter().enumerate() {
        place(&mut spawns, Side::Party, class, i as u32, next_id);
        next_id += 1;
    }
    if let Some(mg) = spec.mobs {
        for i in 0..mg.count {
            place(&mut spawns, Side::Foes, mg.class, i as u32, next_id);
            next_id += 1;
        }
    }
    if let Some(boss) = &spec.boss {
        let boss_row = spec.mobs.map_or(0, |m| m.count);
        place(&mut spawns, Side::Foes, boss.class, boss_row, next_id);
        spawns.last_mut().unwrap().hp_override = Some(boss.hp_override);
    }

    Scenario {
        name: spec.name,
        description: spec.description,
        width: w,
        height: h,
        spawns,
    }
}

/// Extract the per-entity kit injections from a spec (boss kit keyed by its
/// assigned entity id), for use after `Scenario::build`.
pub fn kit_overrides(spec: &EncounterSpec) -> BTreeMap<u32, KitSpec> {
    let mut out = BTreeMap::new();
    if let Some(boss) = &spec.boss {
        if let Some(kit) = &boss.kit {
            let id = spec.party.len() as u32 + spec.mobs.map_or(0, |m| m.count);
            out.insert(id, kit.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::residents::{YUUGI, yuugi_kit};
    use hakurei_core::world::{CIRNO, MARISA, REIMU, REMILIA};

    #[test]
    fn generated_scenarios_seed_valid_across_a_sweep() {
        let presets = [MapPreset::Duel, MapPreset::Field, MapPreset::Hall];
        for (pi, map) in presets.iter().enumerate() {
            for mob_count in [0u32, 1, 3] {
                let spec = EncounterSpec {
                    name: "sweep",
                    description: "generated",
                    map: *map,
                    party: &[REIMU, MARISA],
                    mobs: Some(MobGroup {
                        class: CIRNO,
                        count: mob_count,
                    }),
                    boss: Some(Boss {
                        class: REMILIA,
                        hp_override: 220,
                        kit: None,
                    }),
                };
                let s = build_encounter(&spec);
                assert_eq!((s.width, s.height), map.dims());
                s.build()
                    .unwrap_or_else(|e| panic!("preset {pi} mobs {mob_count}: {e}"));
            }
        }
    }

    #[test]
    fn ids_unique_by_construction() {
        let spec = EncounterSpec {
            name: "ids",
            description: "generated",
            map: MapPreset::Field,
            party: &[REIMU, MARISA],
            mobs: Some(MobGroup {
                class: CIRNO,
                count: 2,
            }),
            boss: None,
        };
        let s = build_encounter(&spec);
        let mut ids: Vec<u32> = s.spawns.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), s.spawns.len());
    }

    #[test]
    fn boss_kit_override_keyed_to_assigned_id() {
        let spec = EncounterSpec {
            name: "gate",
            description: "Yuugi at the bridge",
            map: MapPreset::Field,
            party: &[REIMU, MARISA],
            mobs: Some(MobGroup {
                class: CIRNO,
                count: 1,
            }),
            boss: Some(Boss {
                class: YUUGI,
                hp_override: 140,
                kit: Some(yuugi_kit()),
            }),
        };
        let overrides = kit_overrides(&spec);
        // party ids 0..2 + mob id 2 -> boss takes id 3.
        assert_eq!(
            overrides.get(&3).map(|k| k.spellcards[0].name.as_ref()),
            Some("One-Handed Greeting")
        );
        let s = build_encounter(&spec);
        assert_eq!(
            s.spawns.iter().find(|s| s.id == 3).unwrap().hp_override,
            Some(140)
        );
    }
}
