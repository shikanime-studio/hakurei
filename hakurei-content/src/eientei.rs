//! The duels of the bamboo forest and Eientei: Mokou in her fire, Reisen and
//! Tewi at the gate, Kaguya and Eirin under the moon.
//!
//! Like the Netherworld classes, these live entirely in this crate. The card
//! names are our own.

use crate::boss_attachments::{card, declared, once};
use crate::netherworld::duel;
use hakurei_core::world::FACTION_UNALIGNED;
use hakurei_core::world::character::{ClassId, SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use hakurei_core::world::scenario::Scenario;
use hakurei_core::world::types::{BossPhases, KitSpec};

pub const MOKOU: ClassId = 12;
pub const REISEN: ClassId = 13;
pub const TEWI: ClassId = 14;
pub const KAGUYA: ClassId = 15;
pub const EIRIN: ClassId = 16;

/// A card that rests for two of the caster's turns.
fn rested(card: Spellcard) -> Spellcard {
    Spellcard {
        cooldown: 2,
        ..card
    }
}

fn smoulder() -> Spellcard {
    let burn = SpellEffect::Glyph {
        damage: 3,
        duration: 2,
    };
    rested(card("Smoulder", 3, 4, AoeShape::Radius(1), burn))
}

/// Walks in and sets the ground on fire.
pub fn mokou_kit() -> KitSpec {
    use SpellEffect::Damage;
    KitSpec {
        spellcards: vec![
            card("Same Fight Again", 3, 3, AoeShape::Single, Damage(10)),
            smoulder(),
            once(card("Elbow of Flame", 4, 1, AoeShape::Cross, Damage(14))),
        ],
        budgets: (8, 5),
    }
}

/// At half of her HP she gets up again, brighter.
pub fn mokou_phases(max_hp: u32) -> BossPhases {
    use SpellEffect::Damage;
    BossPhases {
        hp_thresholds: vec![max_hp / 2],
        cards: vec![vec![
            declared(card(
                "Up From the Ashes",
                4,
                4,
                AoeShape::Radius(2),
                Damage(18),
            )),
            card("Same Fight Again", 3, 3, AoeShape::Single, Damage(10)),
            smoulder(),
        ]],
        fired: 0,
    }
}

/// Keeps her distance and makes the shot harder to dodge.
pub fn reisen_kit() -> KitSpec {
    use SpellEffect::{Damage, Freeze};
    KitSpec {
        spellcards: vec![
            card("Long-Eared Shot", 3, 6, AoeShape::Single, Damage(8)),
            once(card("Red Corridor", 4, 6, AoeShape::Beam(8), Damage(11))),
            Spellcard {
                cooldown: 3,
                ..card("Look At Me", 4, 4, AoeShape::Single, Freeze)
            },
        ],
        budgets: (7, 4),
    }
}

/// Digs holes, then drags people into them.
pub fn tewi_kit() -> KitSpec {
    use SpellEffect::{Damage, Glyph, Pull};
    let hole = Glyph {
        damage: 5,
        duration: 3,
    };
    KitSpec {
        spellcards: vec![
            card("Lucky Kick", 3, 1, AoeShape::Single, Damage(11)),
            rested(card("Dug It Earlier", 3, 5, AoeShape::Radius(1), hole)),
            rested(card("This Way, Please", 3, 4, AoeShape::Single, Pull(2))),
        ],
        budgets: (7, 6),
    }
}

/// Stays seated and lets the evening do the work.
pub fn kaguya_kit() -> KitSpec {
    use SpellEffect::{Damage, Freeze};
    KitSpec {
        spellcards: vec![
            card("A Small Favour", 3, 5, AoeShape::Single, Damage(7)),
            declared(card(
                "Five Polite Refusals",
                5,
                6,
                AoeShape::Radius(1),
                Damage(13),
            )),
            Spellcard {
                cooldown: 3,
                ..card("Stay a Little", 4, 4, AoeShape::Single, Freeze)
            },
        ],
        budgets: (8, 3),
    }
}

/// The evening wears on at half and at a quarter of her HP.
pub fn kaguya_phases(max_hp: u32) -> BossPhases {
    use SpellEffect::{Damage, Drain};
    BossPhases {
        hp_thresholds: vec![max_hp / 2, max_hp / 4],
        cards: vec![
            vec![
                declared(card(
                    "The Moon Holds Still",
                    4,
                    6,
                    AoeShape::Radius(2),
                    Damage(15),
                )),
                once(card("One More Round", 4, 4, AoeShape::Single, Drain(4))),
                card("A Small Favour", 3, 5, AoeShape::Single, Damage(7)),
            ],
            vec![
                declared(card(
                    "The Longest Evening",
                    4,
                    7,
                    AoeShape::Radius(3),
                    Damage(18),
                )),
                card("Not Yet", 3, 4, AoeShape::Single, Damage(9)),
            ],
        ],
        fired: 0,
    }
}

/// Never wastes a movement.
pub fn eirin_kit() -> KitSpec {
    use SpellEffect::{Damage, Drain};
    KitSpec {
        spellcards: vec![
            card("Measured Dose", 3, 5, AoeShape::Single, Damage(6)),
            once(card("Bitter Tincture", 4, 4, AoeShape::Single, Drain(3))),
            once(card("Paper Arrow", 5, 6, AoeShape::Beam(8), Damage(9))),
        ],
        budgets: (7, 4),
    }
}

/// She is alone against two, so she needs the extra HP.
pub fn bamboo_fire() -> Scenario {
    duel(
        "bamboo_fire",
        "Firelight duel: Hakurei + Forest of Magic vs Mokou",
        (12, 10),
        FACTION_UNALIGNED,
        &[(MOKOU, (8, 4), Some(190))],
    )
}

pub fn eientei_gate() -> Scenario {
    duel(
        "eientei_gate",
        "Gate duel: Hakurei + Forest of Magic vs Reisen and Tewi",
        (12, 10),
        FACTION_UNALIGNED,
        &[(REISEN, (10, 4), Some(95)), (TEWI, (8, 6), Some(80))],
    )
}

pub fn eientei_moon() -> Scenario {
    duel(
        "eientei_moon",
        "Chapter 3 finale: Hakurei + Forest of Magic vs Kaguya and Eirin",
        (13, 12),
        FACTION_UNALIGNED,
        &[(KAGUYA, (11, 5), Some(140)), (EIRIN, (9, 7), Some(60))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_hand_can_be_emptied_in_one_turn() {
        for kit in [
            mokou_kit(),
            reisen_kit(),
            tewi_kit(),
            kaguya_kit(),
            eirin_kit(),
        ] {
            let total: u32 = kit.spellcards.iter().map(|c| c.ap_cost).sum();
            assert!(total > kit.budgets.0);
            assert!(kit.spellcards.iter().all(|c| c.ap_cost <= kit.budgets.0));
        }
    }
}
