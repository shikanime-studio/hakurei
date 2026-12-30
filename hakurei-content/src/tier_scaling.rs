//! #364: enemy-side tier scaling — ONE shared implementation for the
//! leveled_balance gate and the LIVE battle spawn path.
//!
//! History: every enemy-tier lever (mob HP bulk #135, boss factor, the SDM
//! gatekeeper coupling #389, the bamboo L7 ambush fairy #368, per-tier boss
//! phase depth #141, the L7 mob kit slice #370) lived ONLY in the gate's
//! test-local `build_leveled`. The live `SelectCharacter` join spawned
//! authored-strength enemies at every player level, so the gate's
//! 100.0 -> 87.5 -> 81.2 progression curve was fiction for real players: a
//! live L7 duel fought L1-strength foes. This module is the parity fix —
//! the gate delegates here (telemetry byte-identical, verified by table
//! diff on landing) and the live join applies the same tables through
//! `progression::enemy_tier_for_level`.
//!
//! `tier` is the difficulty rung (1 / 3 / 5 / 7 / 9; the gate measures 1, 3 and
//! 7), NOT the kit tier —
//! kit tiers cap card WIDTH only; these rungs also scale enemy HP, budgets
//! and phase depth.

use hakurei_core::progression::enemy_tier_for_level;
use hakurei_core::world::character::{
    CIRNO, FACTION_FOREST, FACTION_HAKUREI, FACTION_SDM, REMILIA, SpellEffect, Spellcard,
};
use hakurei_core::world::grid::Coord;
use hakurei_core::world::types::{KitSpec, World};

/// The gate's difficulty rung for a player level (#364) lives in core
/// progression (`hakurei_core::progression::enemy_tier_for_level`); this
/// module consumes it via the live join path.

/// Player-team factions (Hakurei shrine + Forest alliance). Mirrors the
/// gate's `is_player_team` — everything else is enemy-side and scales.
fn is_player_team(f: hakurei_core::world::FactionId) -> bool {
    f == FACTION_HAKUREI || f == FACTION_FOREST
}

/// The tier kit a MOB earns from the ladder. At the endgame rung (7) mobs
/// take the same slice players do — wider cards, cheaper AP, more MP — and
/// keep it at lower rungs (L3 stays bulk-only as the mid control cell; L1
/// stays fully authored).
///
/// This is deliberately NOT `sim::kit_for_tier`: the gate's tier kit adds an
/// AP-cost discount and an MP bonus that the shipped player kit path does
/// not (`kit_for_tier` + `milestone_budget_bonus`). The arithmetic here
/// mirrors the gate's `tier_kit` exactly so gate telemetry and live mobs
/// stay identical; closing that player-side kit gap is tracked on #364.
fn mob_tier_kit(class: hakurei_core::world::character::ClassId, tier: u32) -> KitSpec {
    let KitSpec {
        spellcards: full,
        budgets: budget,
    } = crate::kit_for_class(class);
    let n_cards = match tier {
        0..=2 => 1,
        3..=6 => 2,
        _ => 3,
    };
    let ap_discount = match tier {
        0..=2 => 0,
        3..=6 => 1,
        _ => 2,
    };
    let mp_bonus = match tier {
        0..=2 => 0,
        3..=6 => 1,
        _ => 2,
    };
    let ap_bonus = match tier {
        0..=2 => 0,
        3..=6 => 1,
        _ => 2,
    };
    KitSpec {
        spellcards: full
            .into_iter()
            .take(n_cards)
            .map(|c| Spellcard {
                ap_cost: c.ap_cost.saturating_sub(ap_discount).max(1),
                ..c
            })
            .collect(),
        budgets: (budget.0 + ap_bonus, budget.1 + mp_bonus),
    }
}

/// The rungs of the ladder, easiest first.
const RUNGS: [u32; 5] = [1, 3, 5, 7, 9];

/// Enemy HP and damage taken off per easing step, in percent.
const EASING_PCT: u32 = 20;

/// Apply the rung for a player's `level`, made easier by `steps` (see
/// `hakurei_core::progression::easing_steps`).
///
/// A step goes down one rung, and takes 20% off enemy HP and damage: the lower
/// rung alone would do nothing for a new player, and less HP alone does not
/// help a slow player against a boss. The first step also takes away the bosses'
/// counters.
pub fn apply_enemy_scaling(w: &mut World, level: u32, steps: u32, scenario: &str) {
    let level_tier = enemy_tier_for_level(level);
    let rung = RUNGS.iter().position(|t| *t == level_tier).unwrap_or(0);
    let tier = RUNGS[rung.saturating_sub(steps as usize)];
    apply_enemy_tier_scaling(w, tier, scenario);

    let pct = 100 - EASING_PCT * steps.min(3);
    let ease = |n: &mut u32| *n = (*n * pct / 100).max(1);
    let foes = w.entities.values_mut();
    for foe in foes.filter(|e| !is_player_team(e.faction)) {
        if steps > 0 {
            foe.counter = None;
        }
        ease(&mut foe.max_hp);
        foe.hp = foe.max_hp;
        let scripted = foe.script.iter_mut().flat_map(|s| &mut s.cards);
        for card in foe.spellcard_set.iter_mut().chain(scripted) {
            ease_card(card, ease);
        }
    }
    for phases in w.boss_phases.values_mut() {
        phases.hp_thresholds.iter_mut().for_each(ease);
        for card in phases.cards.iter_mut().flatten() {
            ease_card(card, ease);
        }
    }
}

fn ease_card(card: &mut Spellcard, ease: impl Fn(&mut u32)) {
    match &mut card.effect {
        SpellEffect::Damage(damage)
        | SpellEffect::Drain(damage)
        | SpellEffect::Glyph { damage, .. } => ease(damage),
        SpellEffect::Freeze | SpellEffect::Push(_) | SpellEffect::Pull(_) => {}
    }
}

/// HP of a boss's guards, as a share of what the same mob has without a boss.
const GUARD_HP_PCT: u32 = 70;

/// Apply the enemy-side difficulty rung to a built scenario world.
///
/// Call on the freshly built scenario (before or after the player entity is
/// re-kitted — enemy scaling never touches player-team entities). Must run
/// BEFORE any battle starts; the boss-phase attachment inside reads the
/// post-scaling boss max HP (#141), so it must be the LAST word on boss HP.
pub fn apply_enemy_tier_scaling(w: &mut World, tier: u32, scenario: &str) {
    crate::equip_content_classes(w);
    crate::attach_scripts(w, scenario);
    // Endgame composition pressure (#368/#364): bamboo's ambush fairy joins
    // the boss pair at the top rung — the grove demands split attention.
    // Authored lower-rung fields are untouched (the intro stays winnable).
    // Lore note: a TIMED mid-fight rabbit ambush (Eientei flavor) needs a
    // reinforcement scheduler the sim does not have yet; this pre-placed
    // fairy is the honest stand-in.
    if tier >= 7 && scenario == "bamboo_forest" {
        w.spawn_entity(4, CIRNO, FACTION_SDM, Coord::new(10, 6));
    }
    // HP bulk tables (#135/#343): higher rungs meet tougher foes via enemy
    // bulk — the player's own HP is class-fixed, so scaling the enemy pool
    // is the clean lever. Bosses keep their authored identity (#144): a
    // scenario's `hp_override` (Remilia's 220) is an authored design number
    // with phase thresholds tuned against it, so bosses scale by FACTOR and
    // mobs by the flat bulk table.
    // Rung 5 has more HP than rung 7 because its mobs keep their level 1 kit.
    let (mob_bulk, boss_factor): (u32, u32) = match tier {
        0..=2 => (100, 100),
        3..=4 => (125, 115),
        5..=6 => (150, 150),
        7..=8 => (140, 125),
        _ => (165, 150),
    };
    // SDM gatekeeper threat coupling (#389): after the mansion's one losable
    // cell vanished, the marquee raid had become the SAFEST named scenario —
    // inverting the EoSD final-stage identity. Tier-couple the authored boss
    // only: at the mid/top rungs Remilia's hp_override scales above the
    // generic boss factor with an aggression budget (+3ap/+2mp,
    // +4ap/+3mp), restoring genuinely losable mansions without touching L1.
    let is_sdm = scenario == "scarlet_devil_mansion";
    let sdm_boss_factor: u32 = match tier {
        0..=2 => 100,
        3..=4 => 150,
        5..=6 => 165,
        7..=8 => 220,
        _ => 235,
    };
    let sdm_boss_budget: Option<(u32, u32)> = match tier {
        0..=2 => None,
        3..=6 => Some((3, 2)),
        _ => Some((4, 3)),
    };
    let enemy_ids: Vec<u32> = w
        .entities
        .iter()
        .filter(|(_, e)| !is_player_team(e.faction))
        .map(|(id, _)| *id)
        .collect();
    // A boss and her guards fight as one side, so guards carry less of the HP
    // than mobs that are the whole fight.
    let has_boss = enemy_ids.iter().any(|id| w.entities[id].max_hp != 100);
    let mob_hp = if has_boss {
        mob_bulk * GUARD_HP_PCT / 100
    } else {
        mob_bulk
    };
    for id in enemy_ids {
        // Bulk alone saturates (#370/#364): the ladder stretched duration
        // without moving the win split. Couple tier to enemy KIT power: at
        // the top rung mobs earn the tier-kit slice and the boss gains tier
        // budgets while keeping its authored cards (#144 identity).
        let scale_enemy_kits = tier >= 7;
        let is_boss_entity = w.entities[&id].max_hp != 100;
        let e = w.entities.get_mut(&id).unwrap();
        if e.max_hp != 100 {
            // Authored override (boss): scale relative to the class baseline.
            // SDM's gatekeeper uses the tier-coupled factor; every other
            // authored boss keeps the generic bulk.
            let factor = if is_sdm { sdm_boss_factor } else { boss_factor };
            let scaled = ((e.max_hp as u64) * (factor as u64) / 100) as u32;
            e.max_hp = scaled;
            e.hp = scaled;
            // SDM gatekeeper aggression budget (authored cards kept), applied
            // so phase thresholds below still track the final max HP.
            if is_sdm {
                if let (Some((ap, mp)), Some((dap, dmp))) = (e.budget, sdm_boss_budget) {
                    e.budget = Some((ap + dap, mp + dmp));
                }
            }
        } else {
            e.max_hp = mob_hp;
            e.hp = mob_hp;
        }
        if scale_enemy_kits {
            if is_boss_entity {
                // Authored cards kept (#144); budgets alone scale (+2 ap/mp
                // — the boss is not AP-bound at the top rung, income levers
                // saturate).
                if let Some((ap, mp)) = e.budget {
                    e.budget = Some((ap + 2, mp + 2));
                }
            } else {
                let kit = mob_tier_kit(e.class, tier);
                e.spellcard_set = kit.spellcards;
                e.budget = Some(kit.budgets);
            }
        }
    }
    // Boss escalation depth scales with the rung (#141): longer, nastier
    // spellcard sequences at higher tiers. Applied after enemy HP scaling so
    // thresholds use the post-scaling boss max HP. Overwrites any earlier
    // attachment (seed_world's legacy fixed depth-3 included).
    let boss_phase_count: u32 = match tier {
        0..=2 => 2,
        3..=6 => 3,
        _ => 4,
    };
    // A Remilia without phases would have no card to dodge.
    if !is_sdm {
        for e in w.entities.values_mut().filter(|e| e.class == REMILIA) {
            e.spellcard_set
                .push(crate::boss_attachments::star_of_david());
        }
    }
    crate::attach_boss_phases(w, boss_phase_count);

    // The lowest rung is for new players, whose bosses do not counter. The next
    // one shows the rule at half strength.
    let counter_pct = match tier {
        0..=2 => None,
        3..=4 => Some((90, 50)),
        5..=6 => Some((100, 100)),
        7..=8 => Some((110, 100)),
        _ => Some((120, 100)),
    };
    if let Some((hp_pct, damage_pct)) = counter_pct {
        let bosses = w.entities.values_mut();
        for boss in bosses.filter(|e| !is_player_team(e.faction)) {
            boss.counter = crate::boss_attachments::boss_counter(boss.class).map(|mut c| {
                c.hp = c.hp * hp_pct / 100;
                if let SpellEffect::Damage(damage) = &mut c.card.effect {
                    *damage = *damage * damage_pct / 100;
                }
                c
            });
        }
    }

    // Players who leave the marked cells never pay for this, so it raises the
    // price of ignoring declared cards rather than the length of the fight.
    let declared_pct = match tier {
        0..=4 => 100,
        5..=6 => 125,
        7..=8 => 150,
        _ => 175,
    };
    let opening = w
        .entities
        .values_mut()
        .filter(|e| !is_player_team(e.faction));
    let opening = opening.flat_map(|e| {
        let scripted = e.script.iter_mut().flat_map(|s| &mut s.cards);
        e.spellcard_set.iter_mut().chain(scripted)
    });
    let phases = w.boss_phases.values_mut().flat_map(|b| &mut b.cards);
    for card in opening.chain(phases.flatten()).filter(|c| c.declared) {
        if let SpellEffect::Damage(damage) = &mut card.effect {
            *damage = *damage * declared_pct / 100;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenarios::find_scenario;

    fn scaled(scenario: &str, tier: u32) -> World {
        let mut w = find_scenario(scenario).build().expect("scenario builds");
        apply_enemy_tier_scaling(&mut w, tier, scenario);
        w
    }

    fn enemy_ids(w: &World) -> Vec<u32> {
        w.entities
            .iter()
            .filter(|(_, e)| !is_player_team(e.faction))
            .map(|(id, _)| *id)
            .collect()
    }

    #[test]
    fn intro_rung_keeps_authored_field() {
        // Tier 1 = authored intro: no bulk, no factor, SDM boss keeps 220.
        let w = scaled("scarlet_devil_mansion", 1);
        let boss = &w.entities[&2];
        assert_eq!(boss.max_hp, 220, "authored boss HP must survive tier 1");
        assert_eq!(
            w.boss_phases.get(&2).map(|p| p.cards.len()),
            Some(2),
            "#141: intro depth is 2 phases"
        );
    }

    #[test]
    fn mid_rung_scales_bulk_and_sdm_gatekeeper() {
        let w = scaled("scarlet_devil_mansion", 3);
        let boss = &w.entities[&2];
        assert_eq!(boss.max_hp, 330, "220 * 150/100 — SDM tier-coupled factor");
        for id in enemy_ids(&w) {
            let e = &w.entities[&id];
            if e.max_hp != 330 {
                assert_eq!(e.max_hp, 87, "a guard has 70% of the mid-rung bulk");
            }
        }
        assert_eq!(w.boss_phases.get(&2).map(|p| p.cards.len()), Some(3));
    }

    #[test]
    fn top_rung_full_ladder_and_bamboo_ambush() {
        let bamboo = scaled("bamboo_forest", 7);
        assert!(
            bamboo.entities.contains_key(&4),
            "#368: L7 bamboo ambush fairy must join the boss pair"
        );
        let bamboo0 = find_scenario("bamboo_forest").build().unwrap();
        for id in enemy_ids(&bamboo) {
            // The ambush fairy (id 4) exists only in the scaled world; it is
            // a mob (authored 100) by construction.
            let authored = bamboo0.entities.get(&id).map(|e| e.max_hp).unwrap_or(100);
            let e = &bamboo.entities[&id];
            if authored == 100 {
                assert_eq!(e.max_hp, 98, "guards have 70% of the top-rung bulk");
                assert_eq!(
                    e.spellcard_set.len(),
                    3,
                    "#370: top-rung mobs earn the tier kit"
                );
            } else {
                // Bamboo's authored boss override is 150 hp — factor 125.
                assert_eq!(
                    e.max_hp,
                    authored * 125 / 100,
                    "top-rung authored-boss factor"
                );
            }
        }
        let w = scaled("skirmish", 7);
        let skirmish0 = find_scenario("skirmish").build().unwrap();
        for id in enemy_ids(&w) {
            let authored = skirmish0.entities[&id].max_hp;
            let expected = if authored == 100 {
                140
            } else {
                authored * 125 / 100
            };
            assert_eq!(
                w.entities[&id].max_hp, expected,
                "skirmish ladder at top rung"
            );
        }
    }

    #[test]
    fn level_mapping_matches_gate_rungs() {
        assert_eq!(enemy_tier_for_level(1), 1);
        assert_eq!(enemy_tier_for_level(2), 1);
        assert_eq!(enemy_tier_for_level(3), 3);
        assert_eq!(enemy_tier_for_level(4), 3);
        assert_eq!(enemy_tier_for_level(5), 5);
        assert_eq!(enemy_tier_for_level(7), 7);
        assert_eq!(enemy_tier_for_level(8), 7);
        assert_eq!(enemy_tier_for_level(59), 9);
    }

    #[test]
    fn easing_goes_below_the_first_rung_and_keeps_phases_in_range() {
        let eased = |level, steps| {
            let name = "scarlet_devil_mansion";
            let mut w = find_scenario(name).build().unwrap();
            apply_enemy_scaling(&mut w, level, steps, name);
            w
        };
        assert_eq!(eased(7, 0), scaled("scarlet_devil_mansion", 7));
        assert_eq!(eased(1, 0).entities[&2].max_hp, 220);
        assert_eq!(eased(1, 3).entities[&2].max_hp, 88);
        assert_eq!(eased(1, 3).entities[&0], eased(1, 0).entities[&0]);
        for steps in 0..=3 {
            let w = eased(9, steps);
            let mut above = w.entities[&2].max_hp;
            for &threshold in &w.boss_phases[&2].hp_thresholds {
                assert!(threshold < above, "phases stay in order");
                above = threshold;
            }
        }
    }

    #[test]
    fn bosses_counter_from_level_3_until_the_fight_is_eased() {
        let counters = |name, level, steps| {
            let mut w = find_scenario(name).build().unwrap();
            apply_enemy_scaling(&mut w, level, steps, name);
            let hp = |e: &hakurei_core::world::Entity| e.counter.as_ref().map(|c| c.hp);
            w.entities.values().filter_map(hp).collect::<Vec<_>>()
        };
        assert_eq!(counters("scarlet_devil_mansion", 2, 0), []);
        assert_eq!(counters("scarlet_devil_mansion", 3, 0), [49]);
        assert_eq!(counters("scarlet_devil_mansion", 9, 0), [66]);
        assert_eq!(counters("scarlet_devil_mansion", 9, 1), []);
        assert_eq!(counters("netherworld_boss", 5, 0), [45, 45]);
        assert_eq!(counters("skirmish", 9, 0), [], "fairies have none");
    }

    /// The strongest declared card each rung puts in front of the party.
    #[test]
    fn declared_cards_hit_harder_on_higher_rungs() {
        for scenario in ["bamboo_forest", "scarlet_devil_mansion"] {
            let strongest = |tier| {
                let w = scaled(scenario, tier);
                let opening = w.entities.values().flat_map(|e| &e.spellcard_set);
                let phases = w
                    .boss_phases
                    .values()
                    .flat_map(|b| b.cards.iter().flatten());
                opening
                    .chain(phases)
                    .filter(|c| c.declared && !c.name.contains("Final Spark"))
                    .filter_map(|c| match c.effect {
                        SpellEffect::Damage(d) => Some(d),
                        _ => None,
                    })
                    .max()
                    .expect("a boss has a declared card")
            };
            let ladder = [1, 3, 5, 7, 9].map(strongest);
            assert!(ladder.is_sorted() && ladder[1] < ladder[2], "{ladder:?}");
            assert!(ladder[4] < 100, "one card must not take a full health bar");
        }
    }
}
