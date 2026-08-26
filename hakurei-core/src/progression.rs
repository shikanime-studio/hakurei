//! Account-level progression (#79): XP, levels, and unlock slots per class.
//!
//! Pure data + deterministic rules — no actor, transport, or storage
//! coupling. The server owns a `ProgressionStore`; the sim never sees sheets
//! (progression is pre-battle configuration, ADR-001 invariant).
//!
//! Grant rules (slice 1): win 100 / loss 40, with a -25% diminishing factor
//! per repeat of the same scenario within a store's lifetime (anti-farm
//! guard). Level thresholds are cumulative: level N requires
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
/// (0 = first time). Diminishing: each repeat multiplies by 3/4.
pub fn grant_for(won: bool, repeat: u32) -> u64 {
    let base: u64 = if won { 100 } else { 40 };
    let repeats = repeat.min(6);
    base * 3u64.pow(repeats) / 4u64.pow(repeats)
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
        assert_eq!(grant_for(false, 0), 40);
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
