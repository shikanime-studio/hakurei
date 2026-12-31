//! Duels with the residents of Youkai Mountain, Former Hell and Muenzuka. They
//! belong to no chapter: whoever walks by can ask for one.
//!
//! The classes live entirely in this crate, like Meiling (#107). The card names
//! are our own.

use crate::boss_attachments::{card, declared, once};
use crate::scenarios::duel;
use hakurei_core::world::character::{ClassId, SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use hakurei_core::world::scenario::Scenario;
use hakurei_core::world::types::{BossPhases, KitSpec};
use hakurei_core::world::{FACTION_MOUNTAIN, FACTION_UNALIGNED};

// 12 to 16 belong to the third chapter of the story.
pub const MOMIJI: ClassId = 7;
pub const NITORI: ClassId = 8;
pub const YUUGI: ClassId = 9;
pub const PARSEE: ClassId = 10;
pub const KOMACHI: ClassId = 11;

/// A card that moves people, which rests for a turn.
fn shove(name: &'static str, range: u32, effect: SpellEffect) -> Spellcard {
    Spellcard {
        cooldown: 2,
        ..card(name, 3, range, AoeShape::Single, effect)
    }
}

/// A wolf on patrol: she runs you down and stays on you.
pub fn momiji_kit() -> KitSpec {
    use SpellEffect::Damage;
    KitSpec {
        spellcards: vec![
            card("Patrol Fang", 3, 1, AoeShape::Single, Damage(9)),
            card("Seen from the Falls", 3, 4, AoeShape::Single, Damage(5)),
            once(card("White Leaf Circle", 5, 1, AoeShape::Cross, Damage(11))),
        ],
        budgets: (7, 6),
    }
}

/// An engineer who keeps her distance and floods the lane in between.
pub fn nitori_kit() -> KitSpec {
    use SpellEffect::{Damage, Push};
    KitSpec {
        spellcards: vec![
            card("Pressure Valve", 3, 5, AoeShape::Single, Damage(6)),
            declared(card(
                "Whole River at Once",
                4,
                6,
                AoeShape::Beam(10),
                Damage(14),
            )),
            shove("Backwash", 3, Push(2)),
        ],
        budgets: (8, 4),
    }
}

/// Everything within arm's reach is in trouble, and nothing else is.
pub fn yuugi_kit() -> KitSpec {
    use SpellEffect::{Damage, Pull};
    KitSpec {
        spellcards: vec![
            card("One-Handed Greeting", 3, 1, AoeShape::Single, Damage(12)),
            shove("Come Closer", 5, Pull(3)),
            declared(card(
                "Not a Drop Spilled",
                4,
                3,
                AoeShape::Radius(1),
                Damage(16),
            )),
        ],
        budgets: (8, 4),
    }
}

/// Yuugi stops holding back at half of her HP.
pub fn yuugi_phases(max_hp: u32) -> BossPhases {
    use SpellEffect::{Damage, Push};
    BossPhases {
        hp_thresholds: vec![max_hp / 2],
        cards: vec![vec![
            declared(card(
                "The Whole Street Dances",
                4,
                4,
                AoeShape::Radius(2),
                Damage(18),
            )),
            card("One-Handed Greeting", 3, 1, AoeShape::Single, Damage(12)),
            shove("Seen to the Door", 1, Push(3)),
        ]],
        fired: 0,
    }
}

/// Wherever you would like to stand, she has been jealous of it first.
pub fn parsee_kit() -> KitSpec {
    use SpellEffect::{Drain, Glyph};
    KitSpec {
        spellcards: vec![
            card("Green-Eyed Glance", 3, 4, AoeShape::Single, Drain(4)),
            Spellcard {
                cooldown: 3,
                ..card(
                    "Smouldering Bridge",
                    4,
                    5,
                    AoeShape::Radius(1),
                    Glyph {
                        damage: 4,
                        duration: 3,
                    },
                )
            },
        ],
        budgets: (7, 4),
    }
}

/// She decides how far away you are.
pub fn komachi_kit() -> KitSpec {
    use SpellEffect::{Damage, Pull};
    KitSpec {
        spellcards: vec![
            card("Idle Scythe", 3, 2, AoeShape::Single, Damage(10)),
            shove("Shortened River", 7, Pull(4)),
            card("Ferry Toll", 3, 5, AoeShape::Single, Damage(6)),
        ],
        budgets: (8, 4),
    }
}

/// Komachi gets up at two thirds of her HP, and to work at one third.
pub fn komachi_phases(max_hp: u32) -> BossPhases {
    use SpellEffect::{Damage, Pull};
    let scythe = || card("Idle Scythe", 3, 2, AoeShape::Single, Damage(10));
    BossPhases {
        hp_thresholds: vec![max_hp * 2 / 3, max_hp / 3],
        cards: vec![
            vec![
                scythe(),
                shove("Shortened River", 7, Pull(4)),
                declared(card(
                    "Mown Field of Lilies",
                    4,
                    3,
                    AoeShape::Radius(2),
                    Damage(14),
                )),
            ],
            vec![
                scythe(),
                shove("Shortened River", 7, Pull(4)),
                declared(card(
                    "End of the Lunch Break",
                    4,
                    6,
                    AoeShape::Beam(12),
                    Damage(20),
                )),
            ],
        ],
        fired: 0,
    }
}

pub fn mountain_patrol() -> Scenario {
    duel(
        "mountain_patrol",
        "Mountain patrol: Hakurei + Forest of Magic vs Momiji and Nitori",
        (12, 10),
        None,
        FACTION_MOUNTAIN,
        &[(MOMIJI, (8, 4), None), (NITORI, (10, 6), None)],
    )
}

pub fn former_hell() -> Scenario {
    duel(
        "former_hell",
        "Street brawl: Hakurei + Forest of Magic vs Yuugi and Parsee",
        (12, 12),
        None,
        FACTION_UNALIGNED,
        &[(YUUGI, (8, 5), Some(170)), (PARSEE, (10, 7), None)],
    )
}

/// One ferrywoman against two duelists, so she needs the extra HP.
pub fn muenzuka() -> Scenario {
    duel(
        "muenzuka",
        "Riverside duel: Hakurei + Forest of Magic vs Komachi",
        (14, 10),
        None,
        FACTION_UNALIGNED,
        &[(KOMACHI, (11, 4), Some(180))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_hand_can_be_emptied_in_one_turn() {
        for kit in [momiji_kit(), nitori_kit(), yuugi_kit(), komachi_kit()] {
            let total: u32 = kit.spellcards.iter().map(|c| c.ap_cost).sum();
            assert!(total > kit.budgets.0);
            assert!(kit.spellcards.iter().all(|c| c.ap_cost <= kit.budgets.0));
        }
    }
}
