//! Boss phase attachments (#95 prep / lore-critic it1 top fix): which
//! scenario entities carry `BossPhases`, and what those phases are.
//!
//! Data-only. The host (server boot or the campaign harness) applies these
//! to the built world right after `Scenario::build` — the sim already
//! consumes them via `ai::decide` + the #94 threshold machinery.

use hakurei_core::world::character::{SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use hakurei_core::world::types::{BossPhases, World};
use hakurei_core::world::{FACTION_MOUNTAIN, REMILIA};

fn card(name: &'static str, ap: u32, range: u32, aoe: AoeShape, effect: SpellEffect) -> Spellcard {
    Spellcard {
        name,
        ap_cost: ap,
        range,
        aoe,
        effect,
    }
}

/// Remilia Scarlet's SDM duel (TH06 chapter 1 finale), three canon-flavored
/// phases on her 220 HP:
/// - P0 "Scarlet Devil" (>=110): opener — Fate Steal poke pressure.
/// - P1 "Queen of the Night" (<110): Needle burst at close range.
/// - P2 "Vampire Kiss" (<55): Bite AoE lifesteal ender.
pub fn remilia_sdm_phases() -> BossPhases {
    BossPhases {
        hp_thresholds: vec![110, 55],
        cards: vec![
            // Phase 1 kit: drain poke + needle.
            vec![
                card("Fate Steal", 3, 6, AoeShape::Single, SpellEffect::Drain(4)),
                card("Scarlet Needle", 3, 1, AoeShape::Single, SpellEffect::Damage(13)),
            ],
            // Phase 2 kit: needle + bite, tighter and meaner.
            vec![
                card("Scarlet Needle", 3, 1, AoeShape::Single, SpellEffect::Damage(13)),
                card("Vampire Bite", 5, 1, AoeShape::Radius(1), SpellEffect::Drain(6)),
            ],
        ],
        fired: 0,
    }
}

/// Apply every registered boss-phase attachment to a built world.
pub fn attach_boss_phases(w: &mut World) {
    // scarlet_devil_mansion: entity id 2 is Remilia (Mountain faction).
    let is_sdm_boss = w
        .entities
        .get(&2)
        .map(|e| e.class == REMILIA && e.faction == FACTION_MOUNTAIN)
        .unwrap_or(false);
    if is_sdm_boss {
        w.boss_phases.insert(2, remilia_sdm_phases());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenarios::find_scenario;
    use hakurei_core::world::types::Command;
    use hakurei_core::world::grid::Coord;

    #[test]
    fn sdm_boss_carries_three_phase_kits() {
        let mut w = find_scenario("scarlet_devil_mansion").build().unwrap();
        attach_boss_phases(&mut w);
        let phases = w.boss_phases.get(&2).expect("Remilia has phases");
        assert_eq!(phases.hp_thresholds, vec![110, 55]);
        assert_eq!(phases.cards.len(), 2);
        assert_eq!(phases.fired, 0);
        // Base kit unchanged until first threshold.
        assert!(w.entities[&2].spellcard_set.iter().any(|c| c.name == "Fate Steal"));
    }

    #[test]
    fn phases_fire_in_combat() {
        let mut w2 = find_scenario("scarlet_devil_mansion").build().unwrap();
        attach_boss_phases(&mut w2);
        w2.entities.get_mut(&2).unwrap().hp = 100;
        // Cross the threshold via sudden-death chip damage (12+ consecutive
        // no-damage turns chip everyone by 5): 100 -> below 110 fires P0->P1.
        for _ in 0..14 {
            let (next, ev) = hakurei_core::world::sim::step_end_turn(w2);
            w2 = next;
            if ev
                .iter()
                .any(|e| matches!(e, hakurei_core::world::Event::PhaseChanged { .. }))
            {
                return;
            }
        }
        panic!("chip damage never crossed the first threshold");
    }
}
