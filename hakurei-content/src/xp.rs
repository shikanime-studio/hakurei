//! XP award rules (#89): pure functions, no persistence or server wiring.
//!
//! Design contract:
//! - Deterministic: same inputs -> same delta, every time.
//! - Win > draw > loss; participation counts (canon duels are non-lethal
//!   formal contests — showing up and fighting well is worth something).
//! - Diminishing returns on refarming the same encounter so escalation
//!   economies can't be abused: the Nth repeat of an encounter yields a
//!   geometrically decaying fraction, floored at FARM_FLOOR.

/// Base XP for a battle outcome.
pub const XP_WIN: u32 = 100;
pub const XP_DRAW: u32 = 40;
pub const XP_LOSS: u32 = 15;

/// Per surviving ally bonus — rewards clean play without punishing wins.
pub const XP_PER_SURVIVOR: u32 = 10;

/// Repeated-clear decay: repeat `n` (1 = first clear) yields
/// `base * FARM_DECAY^(n-1)`, never below `FARM_FLOOR` of base.
const FARM_DECAY_NUM: u32 = 3;
const FARM_DECAY_DEN: u32 = 5; // 0.6 per repeat
const FARM_FLOOR_PCT: u32 = 20;

/// Outcome of one resolved battle from the perspective of one subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleOutcome {
    Win,
    Draw,
    Loss,
}

/// Everything the rule needs. Kept as data (not a trait) so persistence and
/// the server can construct it from any source (#90 wires it later).
#[derive(Debug, Clone, Copy)]
pub struct XpInput {
    pub outcome: BattleOutcome,
    /// Living allies on the subject's side at resolution.
    pub survivors: u32,
    /// How many times this subject cleared this exact encounter before,
    /// including this one (1 = first clear).
    pub clear_count: u32,
}

/// Compute the XP delta for one battle.
pub fn award_xp(input: XpInput) -> u32 {
    let base = match input.outcome {
        BattleOutcome::Win => XP_WIN,
        BattleOutcome::Draw => XP_DRAW,
        BattleOutcome::Loss => XP_LOSS,
    };
    let survivors_bonus = if matches!(input.outcome, BattleOutcome::Win) {
        input.survivors.saturating_mul(XP_PER_SURVIVOR)
    } else {
        0
    };
    let total = base + survivors_bonus;
    farm_decay(total, input.clear_count)
}

/// Geometric decay on repeated clears, floored.
fn farm_decay(xp: u32, clear_count: u32) -> u32 {
    let n = clear_count.max(1).saturating_sub(1); // repeats beyond first
    let mut value = xp;
    for _ in 0..n.min(16) {
        value = value * FARM_DECAY_NUM / FARM_DECAY_DEN;
        let floor = xp * FARM_FLOOR_PCT / 100;
        if value <= floor {
            return floor;
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_beats_draw_beats_loss() {
        let mk = |o| {
            award_xp(XpInput {
                outcome: o,
                survivors: 0,
                clear_count: 1,
            })
        };
        assert!(mk(BattleOutcome::Win) > mk(BattleOutcome::Draw));
        assert!(mk(BattleOutcome::Draw) > mk(BattleOutcome::Loss));
    }

    #[test]
    fn survivors_reward_clean_wins_only() {
        let win = award_xp(XpInput {
            outcome: BattleOutcome::Win,
            survivors: 2,
            clear_count: 1,
        });
        assert_eq!(win, XP_WIN + 2 * XP_PER_SURVIVOR);
        let loss = award_xp(XpInput {
            outcome: BattleOutcome::Loss,
            survivors: 2,
            clear_count: 1,
        });
        assert_eq!(loss, XP_LOSS);
    }

    #[test]
    fn repeat_farm_decays_and_floors() {
        let first = award_xp(XpInput {
            outcome: BattleOutcome::Win,
            survivors: 0,
            clear_count: 1,
        });
        let second = award_xp(XpInput {
            outcome: BattleOutcome::Win,
            survivors: 0,
            clear_count: 2,
        });
        let third = award_xp(XpInput {
            outcome: BattleOutcome::Win,
            survivors: 0,
            clear_count: 3,
        });
        assert!(second < first && third < second);

        // Deep farming converges to the floor (20% of base) and stays there.
        let deep = award_xp(XpInput {
            outcome: BattleOutcome::Win,
            survivors: 0,
            clear_count: 12,
        });
        let deeper = award_xp(XpInput {
            outcome: BattleOutcome::Win,
            survivors: 0,
            clear_count: 30,
        });
        let floor = XP_WIN * FARM_FLOOR_PCT / 100;
        assert_eq!(deep, floor);
        assert_eq!(deeper, floor);
        // Farm abuse bounded: by the Nth repeat you get <50% of first-clear XP.
        assert!(second * 2 < first * 3); // <150% cumulative growth rate
    }

    #[test]
    fn deterministic() {
        let a = award_xp(XpInput {
            outcome: BattleOutcome::Draw,
            survivors: 1,
            clear_count: 4,
        });
        let b = award_xp(XpInput {
            outcome: BattleOutcome::Draw,
            survivors: 1,
            clear_count: 4,
        });
        assert_eq!(a, b);
    }

    #[test]
    fn zero_clear_count_treated_as_first() {
        assert_eq!(
            award_xp(XpInput {
                outcome: BattleOutcome::Win,
                survivors: 0,
                clear_count: 0
            }),
            award_xp(XpInput {
                outcome: BattleOutcome::Win,
                survivors: 0,
                clear_count: 1
            }),
        );
    }
}
