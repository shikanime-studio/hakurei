//! Boss phase attachments (#95 prep / lore-critic it1 top fix): which
//! scenario entities carry `BossPhases`, and what those phases are.
//!
//! Data-only. The host (server boot or the campaign harness) applies these
//! to the built world right after `Scenario::build` — the sim already
//! consumes them via `ai::decide` + the #94 threshold machinery.

use crate::eientei::{KAGUYA, MOKOU, REISEN, kaguya_phases, mokou_phases};
use crate::meiling::MEILING;
use crate::netherworld::{YOUMU, YUYUKO, yuyuko_phases};
use crate::residents::{KOMACHI, YUUGI, komachi_phases, yuugi_phases};
use hakurei_core::world::REMILIA;
use hakurei_core::world::character::{ClassId, SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use hakurei_core::world::types::{BossPhases, Counter, World};

pub(crate) fn card(
    name: &'static str,
    ap: u32,
    range: u32,
    aoe: AoeShape,
    effect: SpellEffect,
) -> Spellcard {
    Spellcard {
        name: name.into(),
        ap_cost: ap,
        range,
        aoe,
        effect,
        cooldown: 0,
        declared: false,
    }
}

/// A card that can be cast once per turn.
pub(crate) fn once(card: Spellcard) -> Spellcard {
    Spellcard {
        cooldown: 1,
        ..card
    }
}

/// A named card in the canon sense: announced one turn ahead, so the party can
/// leave its cells or break it, then resting for two turns.
pub(crate) fn declared(card: Spellcard) -> Spellcard {
    Spellcard {
        cooldown: 3,
        declared: true,
        ..card
    }
}

pub(crate) fn star_of_david() -> Spellcard {
    declared(card(
        "Heaven's Punishment \"Star of David\"",
        4,
        6,
        AoeShape::Radius(2),
        SpellEffect::Damage(14),
    ))
}

fn spear_the_gungnir() -> Spellcard {
    declared(card(
        "Divine Spear \"Spear the Gungnir\"",
        4,
        8,
        AoeShape::Beam(12),
        SpellEffect::Damage(20),
    ))
}

fn scarlet_gensokyo() -> Spellcard {
    declared(card(
        "\"Scarlet Gensokyo\"",
        5,
        8,
        AoeShape::Radius(3),
        SpellEffect::Damage(18),
    ))
}

/// What a boss declares when the party hurts her too much in one round, as she
/// has it on the middle rung (see `tier_scaling`).
///
/// The HP is more than two actions deal to her, so only a player who spends
/// whole turns on attacks sets it off, and then has to keep a way out. Only
/// Remilia's and Meiling's cards have names from the games.
pub(crate) fn boss_counter(class: ClassId) -> Option<Counter> {
    let (name, hp, radius, damage) = match class {
        REMILIA => ("Curse \"Curse of Vlad Tepes\"", 55, 2, 17),
        MEILING => ("Colorful Sign \"Extreme Color Typhoon\"", 40, 2, 40),
        YOUMU => ("Second Sword, Already Drawn", 45, 2, 40),
        YUYUKO => ("Nobody Leaves the Table", 45, 3, 34),
        YUUGI => ("Now It Is a Party", 45, 2, 40),
        KOMACHI => ("Overtime", 45, 2, 34),
        MOKOU => ("Ashes Stand Up Angry", 45, 2, 28),
        REISEN => ("Don't Look Now", 40, 2, 34),
        KAGUYA => ("A Sixth Request", 45, 3, 34),
        _ => return None,
    };
    let area = AoeShape::Radius(radius);
    let card = declared(card(name, 0, 0, area, SpellEffect::Damage(damage)));
    Some(Counter { card, hp })
}

/// Remilia Scarlet's SDM duel (TH06 chapter 1 finale) escalation.
///
/// `phase_count` selects how many spellcard phases she carries; `max_hp` is her
/// *current* (post tier-bulk-scaling) HP so thresholds stay in range. Higher
/// player tiers (via `attach_boss_phases`) attach MORE phases (#141) — the
/// endgame boss reaches a deeper, nastier sequence than the intro instead of
/// just being a bigger HP sponge.
pub fn remilia_sdm_phases(max_hp: u32, phase_count: u32) -> BossPhases {
    // Escalating kits: opener -> pressure -> (tier-gated) storm -> devil ender.
    // Each phase is a little harder than the last so the escalation reads as
    // behaviour, not just a longer fight (#141). Every phase brings a declared
    // card, the part of the fight that is won by moving.
    let kits: Vec<Vec<Spellcard>> = vec![
        // P0 opener: Fate Steal poke + Scarlet Needle (canon, as authored).
        // Drain kept modest so tier-scaled boss HP (#135) cannot recreate the
        // #144 attrition stalemate (sustain == player throughput) at L3+.
        vec![
            card("Fate Steal", 3, 6, AoeShape::Single, SpellEffect::Drain(2)),
            card(
                "Scarlet Needle",
                3,
                1,
                AoeShape::Single,
                SpellEffect::Damage(13),
            ),
            star_of_david(),
        ],
        // P1 pressure (#165/#160): melee bite window — the L1 finale stays a
        // readable engage check (boss must close). Ranged punishment starts at
        // P2 so tier climb reads as new threats, not just stat scaling.
        vec![
            card(
                "Scarlet Needle",
                3,
                1,
                AoeShape::Single,
                SpellEffect::Damage(13),
            ),
            once(card(
                "Vampire Bite",
                5,
                1,
                AoeShape::Radius(1),
                SpellEffect::Drain(3),
            )),
            spear_the_gungnir(),
        ],
        // P2 pressure (tier 3+): ranged pressure escalates too — Scarlet Rave
        // reaches r5; melee Needle remains the payoff if players close.
        // #365: the melee single-target slot carries a melee-flavoured name —
        // canon TH10.5 "Scarlet Meister" (melee slash) — so name and shape
        // agree. A true storm shape (Radius/Cross Damage) is blocked until the
        // caster gains a self-damage opt-out (sim.rs Damage has none) and the
        // cast AI learns AoE cells; see the issue for the evidence.
        vec![
            card(
                "Scarlet Meister",
                4,
                1,
                AoeShape::Single,
                SpellEffect::Damage(15),
            ),
            once(card(
                "Demon Cradle",
                4,
                5,
                AoeShape::Cross,
                SpellEffect::Damage(9),
            )),
            card(
                "Scarlet Rave",
                4,
                5,
                AoeShape::Single,
                SpellEffect::Damage(11),
            ),
            card(
                "Scarlet Needle",
                3,
                1,
                AoeShape::Single,
                SpellEffect::Damage(13),
            ),
            spear_the_gungnir(),
        ],
        // P3 devil ender (tier 7): biggest hits + ranged cross, NO lifesteal.
        vec![
            card(
                "Scarlet Devil",
                4,
                1,
                AoeShape::Single,
                SpellEffect::Damage(17),
            ),
            card(
                "Scarlet Meister",
                4,
                1,
                AoeShape::Single,
                SpellEffect::Damage(15),
            ),
            once(card(
                "Midnight King",
                5,
                6,
                AoeShape::Cross,
                SpellEffect::Damage(12),
            )),
            scarlet_gensokyo(),
        ],
    ];
    let n = phase_count.min(kits.len() as u32) as usize;
    let cards = kits[..n].to_vec();

    // Threshold fractions per phase count (#141: strictly descending, last > 0).
    // The first phase starts early, since her declared cards come with it.
    let fracs: &[f64] = match n {
        2 => &[0.8, 0.4],
        3 => &[0.8, 0.5, 0.25],
        4 => &[0.6, 0.5, 0.4, 0.3],
        _ => &[0.8, 0.4],
    };
    let mut hp_thresholds: Vec<u32> = fracs
        .iter()
        .map(|f| ((max_hp as f64) * f).round().max(1.0) as u32)
        .collect();
    // Guarantee strictly descending (rounding can collide).
    for i in 1..hp_thresholds.len() {
        if hp_thresholds[i] >= hp_thresholds[i - 1] {
            hp_thresholds[i] = hp_thresholds[i - 1].saturating_sub(1).max(1);
        }
    }
    BossPhases {
        hp_thresholds,
        cards,
        fired: 0,
    }
}

/// Apply every registered boss-phase attachment to a built world.
///
/// `phase_count` ties the boss's escalation depth to the player's kit tier so
/// higher tiers meet a longer spellcard sequence (#141). Call AFTER any enemy
/// HP bulk-scaling so thresholds are computed against the post-scaling max HP.
pub fn attach_boss_phases(w: &mut World, phase_count: u32) {
    // scarlet_devil_mansion: entity id 2 is Remilia (SDM faction, #128).
    // The shipped SDM scenario spawns its boss under FACTION_SDM, but content
    // crates and core each carry a copy of the scenario and one still uses
    // FACTION_MOUNTAIN (#227). Key on the canon identity — entity 2 is
    // Remilia — not the faction tag, or no boss-posture scaffolding exists.
    let is_sdm_boss = w
        .entities
        .get(&2)
        .map(|e| e.class == REMILIA)
        .unwrap_or(false);
    if is_sdm_boss {
        let max_hp = w.entities[&2].max_hp;
        w.boss_phases
            .insert(2, remilia_sdm_phases(max_hp, phase_count));
    }
    for e in w.entities.values() {
        let phases = match e.class {
            YUYUKO => yuyuko_phases(e.max_hp),
            MOKOU => mokou_phases(e.max_hp),
            KAGUYA => kaguya_phases(e.max_hp),
            YUUGI => yuugi_phases(e.max_hp),
            KOMACHI => komachi_phases(e.max_hp),
            _ => continue,
        };
        w.boss_phases.insert(e.id, phases);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenarios::find_scenario;

    #[test]
    fn sdm_boss_carries_three_phase_kits() {
        let mut w = find_scenario("scarlet_devil_mansion").build().unwrap();
        attach_boss_phases(&mut w, 2);
        let phases = w.boss_phases.get(&2).expect("Remilia has phases");
        assert_eq!(phases.hp_thresholds, vec![176, 88]);
        assert_eq!(phases.cards.len(), 2);
        assert_eq!(phases.fired, 0);
        // Base kit unchanged until first threshold.
        assert!(
            w.entities[&2]
                .spellcard_set
                .iter()
                .any(|c| c.name == "Fate Steal")
        );
    }

    #[test]
    fn phases_fire_in_combat() {
        let mut w2 = find_scenario("scarlet_devil_mansion").build().unwrap();
        attach_boss_phases(&mut w2, 2);
        w2.entities.get_mut(&2).unwrap().hp = 180;
        // Cross the threshold via sudden-death chip damage (12+ consecutive
        // no-damage turns chip everyone by 5): 180 -> below 176 fires P0->P1.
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

    #[test]
    fn sdm_boss_attaches_despite_mountain_faction() {
        let mut w = find_scenario("scarlet_devil_mansion").build().unwrap();
        assert_eq!(w.entities[&2].faction, hakurei_core::world::FACTION_SDM);
        attach_boss_phases(&mut w, 3);
        assert!(
            w.boss_phases.contains_key(&2),
            "boss phases must attach regardless of faction tag"
        );
    }

    // #365: card names must agree with their AoE shape. The melee
    // single-target slot is canon "Scarlet Meister" (TH10.5 melee slash); no
    // area-attack name ("storm") may ship on an AoeShape::Single card until a
    // true storm shape is safe (Damage has no caster opt-out in sim.rs).
    #[test]
    fn meister_replaces_storm_in_melee_single_target_slot() {
        let mut w = find_scenario("scarlet_devil_mansion").build().unwrap();
        attach_boss_phases(&mut w, 4);
        let phases = w.boss_phases.get(&2).expect("Remilia has phases");
        for kit in &phases.cards {
            for c in kit {
                assert!(
                    !c.name.to_lowercase().contains("storm") || c.aoe != AoeShape::Single,
                    "area-flavoured name on a single-target card: {}",
                    c.name
                );
            }
        }
        let meister = phases.cards[2]
            .iter()
            .find(|c| c.name == "Scarlet Meister")
            .expect("P2 melee slot keeps a card");
        assert_eq!(meister.ap_cost, 4);
        assert_eq!(meister.range, 1);
        assert_eq!(meister.aoe, AoeShape::Single);
        assert_eq!(meister.effect, SpellEffect::Damage(15));
    }
}
