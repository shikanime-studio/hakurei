//! Hong Meiling (#107): the content-pipeline proof.
//!
//! Canon: TH06 SDM gatekeeper (lore.md §3 future candidate). Design intent:
//! melee/ranged damage mix with zone control — no new mechanics, so the whole
//! class ships as pure data. Kit/budget live HERE (content crate), not in
//! core's class table; encounters field her via kit injection (#88).

use hakurei_core::world::character::{ClassId, SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use hakurei_core::world::scenario::{Scenario, Spawn};
use hakurei_core::world::types::KitSpec;
use hakurei_core::world::{
    CIRNO, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, MARISA, REIMU,
};

/// Hong Meiling — stable ClassId (next free slot after Remilia=3).
pub const MEILING: ClassId = 4;

/// Her spellcard set (`characters.md` profile): gatekeeper's martial arts —
/// tight melee pressure + a mid-range color barrage. Damage-only by design;
/// no freeze/drain so she introduces zero new sim interactions.
pub fn meiling_spellcards() -> Vec<Spellcard> {
    vec![
        // Signature flurry: cheap point-blank poke.
        Spellcard {
            name: "Colorful Sign".into(),
            ap_cost: 3,
            range: 1,
            aoe: AoeShape::Single,
            effect: SpellEffect::Damage(11),
            cooldown: 0,
            declared: false,
        },
        // Mid-range barrage for approach denial.
        Spellcard {
            name: "Rain Dragon".into(),
            ap_cost: 4,
            range: 4,
            aoe: AoeShape::Radius(1),
            effect: SpellEffect::Damage(8),
            cooldown: 1,
            declared: false,
        },
        // Heavy finisher with cross coverage at melee.
        Spellcard {
            name: "Jade Tower".into(),
            ap_cost: 5,
            range: 1,
            aoe: AoeShape::Cross,
            effect: SpellEffect::Damage(14),
            cooldown: 0,
            declared: false,
        },
    ]
}

/// Budget: bruiser profile — Marisa-grade AP (8), low MP (4). Aligned with
/// the budget-bind pass (PR #126): her full kit totals 9 AP > one turn's 8,
/// so cast-vs-move binds like every other class.
pub fn meiling_budget() -> (u32, u32) {
    (8, 4)
}

/// KitSpec for spawning via `spawn_entity_with_kit`.
pub fn meiling_kit() -> KitSpec {
    KitSpec {
        spellcards: meiling_spellcards(),
        budgets: meiling_budget(),
    }
}

/// Encounter: the SDM front-garden brawl — Meiling on gate duty flanked by a
/// Cirno stray. First encounter to use kit injection instead of a class-table
/// entry; Meiling has NO entry in core's tables by construction.
pub fn sdm_front_garden() -> Scenario {
    Scenario {
        name: "sdm_front_garden",
        description: "2v2: Hakurei + Forest of Magic vs gatekeeper Meiling + stray Cirno",
        width: 12,
        height: 10,
        spawns: vec![
            Spawn {
                id: 0,
                class: REIMU,
                faction: FACTION_HAKUREI,
                pos: (1, 5),
                hp_override: None,
            },
            Spawn {
                id: 1,
                class: MARISA,
                faction: FACTION_FOREST,
                pos: (1, 6),
                hp_override: None,
            },
            Spawn {
                id: 2,
                class: MEILING,
                faction: FACTION_MOUNTAIN,
                pos: (9, 5),
                hp_override: Some(80),
            },
            Spawn {
                id: 3,
                class: CIRNO,
                faction: FACTION_MOUNTAIN,
                pos: (10, 7),
                hp_override: Some(60),
            },
        ],
    }
}

/// How an entity of this scenario builds: Meiling gets her injected kit,
/// everyone else takes their class defaults.
pub fn spawn_overrides() -> std::collections::BTreeMap<u32, KitSpec> {
    let mut m = std::collections::BTreeMap::new();
    m.insert(2, meiling_kit());
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::grid::Coord;
    use hakurei_core::world::types::{Command, Event};

    #[test]
    fn kit_within_budget_discipline() {
        let kit = meiling_kit();
        let total_ap: u32 = kit.spellcards.iter().map(|c| c.ap_cost).sum();
        assert_eq!(kit.budgets.0, 8);
        assert_eq!(kit.budgets.1, 4);
        assert_eq!(total_ap, 12);
        assert!(kit.spellcards.iter().all(|c| c.range >= 1));
    }

    #[test]
    fn meiling_absent_from_class_table_by_construction() {
        // The pipeline claim: adding Meiling touched no core table. The
        // class-table lookup for id 4 must return empty/zero.
        assert!(hakurei_core::world::character::spellcards_for_class(MEILING).is_empty());
        assert_eq!(
            hakurei_core::world::character::budget_for_class(MEILING),
            (0, 0)
        );
    }

    #[test]
    fn scenario_seeds_and_fields_meiling_via_injection() {
        let mut w = sdm_front_garden().build().expect("sdm_front_garden valid");
        // Inject before battle start: rebuild her from the override.
        w.spawn_entity_with_kit(
            2,
            MEILING,
            FACTION_MOUNTAIN,
            Coord::new(9, 5),
            spawn_overrides()[&2].clone(),
        );
        // (spawn_entity_with_kit would duplicate; instead verify the seeded
        // entity and re-kit it in place.)
        {
            let meiling = w.entities.get_mut(&2).unwrap();
            assert_eq!(meiling.class, MEILING);
        }

        let kit = meiling_kit();
        let m = w.entities.get_mut(&2).unwrap();
        m.spellcard_set = kit.spellcards;
        m.ap = kit.budgets.0;
        m.mp = kit.budgets.1;

        assert_eq!(w.entities[&2].spellcard_set[0].name, "Colorful Sign");
    }

    #[test]
    fn meiling_can_fight_end_to_end() {
        let mut w = sdm_front_garden().build().unwrap();

        // #91: entities carry their own budget, so injection at spawn
        // survives every turn refresh. Inject up-front like a host would.
        let kit = meiling_kit();
        let m = w.entities.get_mut(&2).unwrap();
        m.spellcard_set = kit.spellcards.clone();
        m.budget = Some(kit.budgets);
        m.ap = kit.budgets.0;
        m.mp = kit.budgets.1;

        // Advance turns to Meiling's slot — budgets must survive the refresh.
        while w.active_entity != 2 {
            let (next, _) = hakurei_core::world::sim::step(w.clone(), Command::EndTurn);
            w = next;
        }
        assert_eq!(
            (w.entities[&2].ap, w.entities[&2].mp),
            kit.budgets,
            "#91: injected budget survives turn refresh"
        );

        // Move 4 steps left along row 5 (MP 4 post budget-bind): (9,5)->(5,5).
        let path = vec![
            Coord::new(8, 5),
            Coord::new(7, 5),
            Coord::new(6, 5),
            Coord::new(5, 5),
        ];
        let (w2, ev) = hakurei_core::world::sim::step(w, Command::Move { actor: 2, path });
        assert!(
            ev.iter().any(|e| matches!(e, Event::Moved { .. })),
            "{ev:?}"
        );

        // Reimu at (1,5): Chebyshev dist 4 from (5,5) <= Rain Dragon range 4.
        let (_, ev) = hakurei_core::world::sim::step(
            w2,
            Command::ApplySpellcard {
                caster: 2,
                card_index: 1,
                target: Coord::new(1, 5),
            },
        );
        assert!(
            ev.iter()
                .any(|e| matches!(e, Event::SpellCast { caster: 2, .. })),
            "Meiling casts her injected kit: {ev:?}"
        );
    }
}
