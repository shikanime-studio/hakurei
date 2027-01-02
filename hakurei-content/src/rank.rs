//! Ranked duels: one player against another, both at the same level
//! (docs/design/gdd.md, "Ranked duels").

/// The level at which everybody plays them: the first with a full deck, and
/// without the gifts of higher levels.
pub const RANKED_LEVEL: u32 = 5;

/// The rating of somebody who has never played.
pub const FIRST_RATING: i32 = 1000;

/// The most that one duel can change a rating.
const STAKE: f64 = 32.0;

/// How many duels of the same two players count within a day.
pub const RANKED_PAIR_A_DAY: i64 = 3;

/// What players of a rating are called, from this rating on.
#[derive(Debug, PartialEq, Eq)]
pub struct Rank {
    pub from: i32,
    pub name: &'static str,
}

/// From the lowest to the highest.
pub const RANKS: &[Rank] = &[
    Rank {
        from: i32::MIN,
        name: "Curious fairy",
    },
    Rank {
        from: 950,
        name: "Shrine visitor",
    },
    Rank {
        from: 1050,
        name: "Card duelist",
    },
    Rank {
        from: 1150,
        name: "Incident resolver",
    },
    Rank {
        from: 1300,
        name: "Terror of the lake",
    },
    Rank {
        from: 1500,
        name: "Legend of Gensokyo",
    },
];

pub fn rank_of(rating: i32) -> &'static Rank {
    let reached = RANKS.iter().rev().find(|rank| rating >= rank.from);
    reached.unwrap_or(&RANKS[0])
}

/// How much a duel changes the rating of a player: `score` is 1 for a win, 0 for a
/// loss and 0.5 for a draw. The other's rating changes by as much the other way.
pub fn rating_change(own: i32, other: i32, score: f64) -> i32 {
    let expected = 1.0 / (1.0 + 10f64.powf(f64::from(other - own) / 400.0));
    (STAKE * (score - expected)).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surprise_counts_more() {
        assert_eq!(rating_change(1000, 1000, 1.0), 16);
        assert_eq!(rating_change(1000, 1000, 0.5), 0);
        assert!(rating_change(1000, 1200, 1.0) > 16);
        assert!(rating_change(1200, 1000, 1.0) < 16);
        for (own, other) in [(1000, 1003), (900, 1411), (1500, 1499)] {
            for score in [0.0, 0.5, 1.0] {
                let change = rating_change(own, other, score);
                assert_eq!(change, -rating_change(other, own, 1.0 - score));
            }
        }
    }

    #[test]
    fn every_rating_has_a_rank() {
        assert!(RANKS.is_sorted_by_key(|rank| rank.from));
        assert_eq!(rank_of(FIRST_RATING).name, "Shrine visitor");
        assert_eq!(rank_of(-5), &RANKS[0]);
        assert_eq!(rank_of(949), &RANKS[0]);
        assert_eq!(rank_of(950), &RANKS[1]);
        assert_eq!(rank_of(9000), &RANKS[5]);
    }

    #[test]
    fn a_ranked_deck_is_full_and_has_no_gifts() {
        use hakurei_core::progression::{kit_tier_for_level, milestone_budget_bonus};
        let tier = kit_tier_for_level(RANKED_LEVEL);
        assert_eq!(tier, kit_tier_for_level(99));
        assert!(tier > kit_tier_for_level(RANKED_LEVEL - 1));
        assert_eq!(milestone_budget_bonus(RANKED_LEVEL), (0, 0));
    }
}
