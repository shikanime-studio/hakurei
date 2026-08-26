//! Account-level progression (#79): XP, levels, and unlock slots per class.
//!
//! Pure data + deterministic rules — no actor, transport, or storage
//! coupling. The server owns a `ProgressionStore`; the sim never sees sheets
//! (progression is pre-battle configuration, ADR-001 invariant).
//!
//! Grant rules (slice 1 + #230): win 100 / loss 60, with a -25% diminishing
//! factor per repeat of the same scenario (anti-farm guard; losses exempt the
//! first repeat and floor at half base so beginners keep earning). Level
//! thresholds are cumulative: level N requires
//! `100 * N * (N + 1) / 2` total XP (arithmetic series — smooth early curve).

use std::collections::HashMap;

/// One subject's persistent sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSheet {
    pub subject: String,
    pub xp: u64,
    pub level: u32,
    /// Repeat counter per scenario for the diminishing grant (session-scope).
    pub scenario_plays: HashMap<String, u32>,
}

impl CharacterSheet {
    pub fn new(subject: impl Into<String>) -> Self {
        Self {
            subject: subject.into(),
            xp: 0,
            level: 1,
            scenario_plays: HashMap::new(),
        }
    }

    /// Total XP required to reach `level` (cumulative threshold).
    fn threshold(level: u32) -> u64 {
        let n = u64::from(level);
        100 * n * (n + 1) / 2
    }

    /// Apply an XP grant, advancing the level while thresholds hold.
    /// Returns the number of levels gained.
    fn apply_xp(&mut self, amount: u64) -> u32 {
        self.xp += amount;
        let before = self.level;
        while Self::threshold(self.level + 1) <= self.xp {
            self.level += 1;
        }
        self.level - before
    }
}

/// XP for a resolved battle. `won` = the subject's side took the winner.
/// `repeat` = how many times this subject already played this scenario
/// (0 = first time).
///
/// #230: losses are learning reps, not farm. The loss base is raised to 60
/// (60% of a win), the FIRST repeat is exempt from decay, and the loss grant
/// never falls below half base — three straight losses at one scenario pay
/// 165 XP >= 1.5x a single win. Wins keep the strict anti-farm geometric
/// decay (100, 75, 56...) unchanged.
pub fn grant_for(won: bool, repeat: u32) -> u64 {
    if won {
        let base: u64 = 100;
        let repeats = repeat.min(6);
        return base * 3u64.pow(repeats) / 4u64.pow(repeats);
    }
    let base: u64 = 60;
    if repeat <= 1 {
        return base; // first two plays at full loss value (learning reps)
    }
    let repeats = (repeat - 1).min(6);
    let decayed = base * 3u64.pow(repeats) / 4u64.pow(repeats);
    let floored = decayed.max(base / 2); // losing never approaches zero
    // Anti-inversion (Cycle-6 panel): a loss must never out-pay a win at the
    // same repeat index — the 30 floor would exceed the capped win tail
    // (23 at repeat 5), making losing the optimal farm route.
    floored.min(grant_for(true, repeat).saturating_sub(1))
}

/// Outcome of a resolved battle for one subject.
pub struct BattleOutcome {
    pub won: bool,
    pub scenario: String,
}

/// Record a resolved battle into the sheet; returns (xp granted, levels gained).
pub fn record_battle(sheet: &mut CharacterSheet, outcome: &BattleOutcome) -> (u64, u32) {
    let plays = sheet
        .scenario_plays
        .entry(outcome.scenario.clone())
        .or_insert(0);
    let grant = grant_for(outcome.won, *plays);
    *plays += 1;
    let levels = sheet.apply_xp(grant);
    (grant, levels)
}

/// In-memory progression store keyed by subject. The Postgres-backed store
/// wraps this same map with load/save through the checkpoint pool.
#[derive(Default)]
pub struct ProgressionStore {
    sheets: HashMap<String, CharacterSheet>,
}

impl ProgressionStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, subject: &str) -> Option<&CharacterSheet> {
        self.sheets.get(subject)
    }

    pub fn get_or_create(&mut self, subject: &str) -> &mut CharacterSheet {
        self.sheets
            .entry(subject.to_string())
            .or_insert_with(|| CharacterSheet::new(subject))
    }

    /// Record a resolved battle for `subject`; returns (xp, levels gained).
    pub fn record(&mut self, subject: &str, outcome: &BattleOutcome) -> (u64, u32) {
        let sheet = self.get_or_create(subject);
        record_battle(sheet, outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_win_grants_full_xp_and_first_level() {
        let mut s = CharacterSheet::new("p");
        // Level 2 threshold is 300; a single 100-grant must not reach it.
        let (xp, levels) = record_battle(
            &mut s,
            &BattleOutcome {
                won: true,
                scenario: "skirmish".into(),
            },
        );
        assert_eq!(xp, 100);
        assert_eq!(levels, 0);
        assert_eq!(s.level, 1);
    }

    #[test]
    fn wins_accumulate_to_level_up() {
        let mut s = CharacterSheet::new("p");
        let o = BattleOutcome {
            won: true,
            scenario: "skirmish".into(),
        };
        // Diminishing: 100, 75, 56... cumulative crosses 300 at ~5 wins.
        let mut total = 0;
        for _ in 0..10 {
            let (g, _) = record_battle(&mut s, &o);
            total += g;
        }
        assert!(s.level > 1, "ten wins must level up (total {total})");
    }

    #[test]
    fn diminishing_repeat_grant_shrinks() {
        assert!(grant_for(true, 0) > grant_for(true, 1));
        assert!(grant_for(true, 1) > grant_for(true, 2));
        assert_eq!(grant_for(false, 0), 60);
    }

    /// #230 acceptance: three consecutive losses at one scenario yield at
    /// least 1.5x a single win's XP (learning reps stay valuable).
    #[test]
    fn three_losses_beat_one_point_five_wins() {
        let three_losses = grant_for(false, 0) + grant_for(false, 1) + grant_for(false, 2);
        let win = grant_for(true, 0);
        assert!(
            three_losses * 2 >= win * 3,
            "3 losses ({three_losses}) must be >= 1.5x a win ({win})"
        );
    }

    /// #230 acceptance: anti-farm preserved — repeated WINS still decay.
    #[test]
    fn win_farming_still_decays() {
        let first = grant_for(true, 0);
        let fifth = grant_for(true, 4);
        assert!(fifth < first, "win repeat 5 ({fifth}) must decay below first ({first})");
    }

    /// #230: the loss grant floors at half base while that stays under the
    /// win tail; the anti-inversion clamp caps it below the win grant at
    /// deep repeats instead (a loss never out-pays a win at the same index).
    /// #252: enforce a MINIMUM margin too — the tail premium is +1 XP at
    /// indices 5-7, fragile against any future multiplier/rounding change.
    /// The floor is 1 today (the current curve's honest tail); a conscious
    /// constant, bumpable when the curve is deliberately retuned.
    #[test]
    fn deep_loss_repeat_never_outpays_win() {
        const MIN_WIN_PREMIUM: u64 = 1;
        for repeat in 0..40 {
            let loss = grant_for(false, repeat);
            let win = grant_for(true, repeat);
            assert!(
                win - loss >= MIN_WIN_PREMIUM,
                "repeat {repeat}: win premium ({}) below floor {MIN_WIN_PREMIUM} (win {win}, loss {loss})",
                win - loss
            );
        }
        // The floor binds once decay reaches it (repeat 4: decayed 30) and the
        // clamp dominates afterwards (repeat 5+: capped just under the win tail).
        assert_eq!(grant_for(false, 4), 30, "floor applies once decay reaches it");
        assert_eq!(grant_for(false, 5), 22, "clamped to win tail 23 minus 1");
        assert_eq!(grant_for(false, 50), 16, "deep loss follows the capped win tail");
    }

    #[test]
    fn store_records_per_subject() {
        let mut store = ProgressionStore::new();
        let o = BattleOutcome {
            won: true,
            scenario: "sdm".into(),
        };
        let (a, _) = store.record("x", &o);
        let (b, _) = store.record("y", &o);
        assert_eq!(a, b, "fresh subjects get identical grants");
        let (c, _) = store.record("x", &o);
        assert!(c < a, "repeat grant diminishes for x only");
    }
}
