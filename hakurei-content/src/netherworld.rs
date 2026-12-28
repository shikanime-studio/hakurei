//! The Netherworld duels: Youmu on the stairs, Yuyuko under the tree.
//!
//! Both classes live entirely in this crate, like Meiling (#107). The card
//! names are our own.

use crate::boss_attachments::{card, declared, once};
use hakurei_core::world::character::{ClassId, SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use hakurei_core::world::scenario::{Scenario, Spawn};
use hakurei_core::world::types::{BossPhases, KitSpec};
use hakurei_core::world::{
    FACTION_FOREST, FACTION_HAKUREI, FACTION_UNALIGNED, FactionId, MARISA, REIMU,
};

pub const YOUMU: ClassId = 5;
pub const YUYUKO: ClassId = 6;

/// Fast and close: she crosses the stairs in one turn.
pub fn youmu_kit() -> KitSpec {
    use SpellEffect::Damage;
    KitSpec {
        spellcards: vec![
            card("Petal-Parting Cut", 3, 1, AoeShape::Single, Damage(10)),
            card("Half-Ghost Errand", 3, 4, AoeShape::Single, Damage(6)),
            once(card("Swept-Stair Whirl", 5, 1, AoeShape::Cross, Damage(12))),
        ],
        budgets: (7, 6),
    }
}

/// Slow and far-reaching: she would rather not leave her seat.
pub fn yuyuko_kit() -> KitSpec {
    use SpellEffect::{Damage, Drain};
    KitSpec {
        spellcards: vec![
            card("Lantern Moth", 3, 5, AoeShape::Single, Damage(7)),
            once(card("One More Helping", 4, 3, AoeShape::Single, Drain(4))),
            declared(card(
                "Uninvited Spring",
                5,
                5,
                AoeShape::Radius(1),
                Damage(12),
            )),
        ],
        budgets: (8, 3),
    }
}

/// Yuyuko's hands as the feast goes on, opened at half and a quarter of her HP.
pub fn yuyuko_phases(max_hp: u32) -> BossPhases {
    use SpellEffect::{Damage, Drain, Freeze};
    BossPhases {
        hp_thresholds: vec![max_hp / 2, max_hp / 4],
        cards: vec![
            vec![
                declared(card(
                    "Roll Call of Lights",
                    4,
                    5,
                    AoeShape::Radius(2),
                    Damage(14),
                )),
                once(card("One More Helping", 4, 3, AoeShape::Single, Drain(4))),
                Spellcard {
                    cooldown: 3,
                    ..card("Hush at the Table", 4, 4, AoeShape::Single, Freeze)
                },
            ],
            vec![
                declared(card(
                    "Four Hundred Lanterns",
                    4,
                    6,
                    AoeShape::Radius(2),
                    Damage(18),
                )),
                card("Last Course", 3, 4, AoeShape::Single, Damage(9)),
            ],
        ],
        fired: 0,
    }
}

/// Reimu and Marisa on the left against `foes`, who all belong to `faction`.
pub(crate) fn duel(
    name: &'static str,
    description: &'static str,
    size: (u32, u32),
    faction: FactionId,
    foes: &[(ClassId, (i32, i32), Option<u32>)],
) -> Scenario {
    let row = size.1 as i32 / 2;
    let mut spawns = vec![
        Spawn {
            id: 0,
            class: REIMU,
            faction: FACTION_HAKUREI,
            pos: (1, row - 1),
            hp_override: None,
        },
        Spawn {
            id: 1,
            class: MARISA,
            faction: FACTION_FOREST,
            pos: (1, row),
            hp_override: None,
        },
    ];
    spawns.extend(
        foes.iter()
            .zip(2..)
            .map(|(&(class, pos, hp_override), id)| Spawn {
                id,
                class,
                faction,
                pos,
                hp_override,
            }),
    );
    Scenario {
        name,
        description,
        width: size.0,
        height: size.1,
        spawns,
    }
}

/// One swordswoman against two duelists, so she needs the extra HP.
pub fn netherworld_steps() -> Scenario {
    duel(
        "netherworld_steps",
        "Stairs duel: Hakurei + Forest of Magic vs Youmu",
        (12, 8),
        FACTION_UNALIGNED,
        &[(YOUMU, (9, 3), Some(170))],
    )
}

pub fn netherworld_boss() -> Scenario {
    duel(
        "netherworld_boss",
        "Chapter 2 finale: Hakurei + Forest of Magic vs Yuyuko and Youmu",
        (12, 12),
        FACTION_UNALIGNED,
        &[(YUYUKO, (10, 5), Some(130)), (YOUMU, (8, 7), Some(55))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_hand_can_be_emptied_in_one_turn() {
        for kit in [youmu_kit(), yuyuko_kit()] {
            let total: u32 = kit.spellcards.iter().map(|c| c.ap_cost).sum();
            assert!(total > kit.budgets.0);
            assert!(kit.spellcards.iter().all(|c| c.ap_cost <= kit.budgets.0));
        }
    }
}
