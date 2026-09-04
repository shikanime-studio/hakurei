//! Character sheets (#79/#90): account-level progression per session subject.
//!
//! The sheet (level, xp, unlocked spellcards) configures how a subject's
//! entities spawn; it is NOT part of the authoritative sim. Persistence rides
//! the same Postgres as ADR-004 checkpoints, with an in-memory fallback when
//! `DATABASE_URL` is unset so dev stays frictionless.

use hakurei_content::{BattleOutcome, XpInput, award_xp};
use sqlx::postgres::PgPoolOptions;

/// One subject's progression state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSheet {
    pub level: u32,
    pub xp: u64,
    /// Spellcard names unlocked beyond the class baseline (empty at L1).
    pub unlocks: Vec<String>,
    /// #216: per-scenario play counts (the anti-farm decay state). Persisted
    /// so a restart cannot reset diminishing grants and reopen farm routes.
    pub plays: std::collections::HashMap<String, u32>,
    /// #183 slice 1: spell-point build (kit card index -> invested points,
    /// cap 5). Persisted; empty map = uninvested default build.
    pub spell_points: std::collections::HashMap<u32, u32>,
}

impl Default for CharacterSheet {
    fn default() -> Self {
        Self {
            level: 1,
            xp: 0,
            unlocks: Vec::new(),
            plays: std::collections::HashMap::new(),
            spell_points: std::collections::HashMap::new(),
        }
    }
}

/// XP required to reach `level` from level 1 (cumulative).
/// #184 slice 1: this is now a DELEGATION to the single source of truth in
/// hakurei-core — the duplicate definition here is what let the live store
/// level at half the HUD's advertised pace (#292 root cause).
pub fn xp_for_level(level: u32) -> u64 {
    hakurei_core::progression::xp_to_reach(level)
}

impl CharacterSheet {
    /// Record one battle result and return the levels gained.
    pub fn record_battle(
        &mut self,
        outcome: BattleOutcome,
        survivors: u32,
        clear_count: u32,
    ) -> u32 {
        let gained = award_xp(XpInput {
            outcome,
            survivors,
            clear_count,
        }) as u64;
        self.xp += gained;
        let before = self.level;
        while self.level < 60 && self.xp >= xp_for_level(self.level + 1) {
            self.level += 1;
        }
        self.level - before
    }

    /// The effective kit tier for spawning: level gates which class cards are
    /// available (L1: first card only, L3: first two, L5+: all). Efficiency
    /// upgrades, never raw damage inflation (#80 balance rule).
    pub fn kit_tier(&self) -> usize {
        match self.level {
            0..=2 => 1,
            3..=4 => 2,
            _ => 3,
        }
    }
}

/// Storage backends. Postgres when configured, in-memory otherwise.
#[derive(Clone, Default)]
pub struct SheetStore {
    mem: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, CharacterSheet>>>,
    pool: Option<sqlx::PgPool>,
}

impl SheetStore {
    /// Shared handle: clones share the same backing map (the durable view
    /// the reset path reads through).
    pub fn clone_store(&self) -> Self {
        self.clone()
    }

    /// Open against `DATABASE_URL` if set (migrations run via sqlx), else
    /// in-memory.
    pub async fn connect() -> Self {
        match std::env::var("DATABASE_URL") {
            Ok(url) if !url.is_empty() => {
                match PgPoolOptions::new().max_connections(2).connect(&url).await {
                    Ok(pool) => {
                        let _ = sqlx::migrate!("./migrations").run(&pool).await;
                        Self {
                            mem: Default::default(),
                            pool: Some(pool),
                        }
                    }
                    // A broken DB must not kill boot; degrade to memory.
                    Err(_) => Self::default(),
                }
            }
            _ => Self::default(),
        }
    }

    /// Load a sheet (defaults for unknown subjects).
    pub async fn load(&self, subject: &str) -> CharacterSheet {
        if let Some(pool) = &self.pool {
            if let Ok(row) = sqlx::query_as::<_, (i64, i64, serde_json::Value, serde_json::Value, serde_json::Value)>(
                "SELECT level, xp, unlocks, plays, spell_points FROM character_sheet WHERE subject = $1",
            )
            .bind(subject)
            .fetch_one(pool)
            .await
            {
                let unlocks = serde_json::from_value(row.2).unwrap_or_default();
                let plays = serde_json::from_value(row.3).unwrap_or_default();
                let spell_points = serde_json::from_value(row.4).unwrap_or_default();
                return CharacterSheet {
                    level: row.0.max(1) as u32,
                    xp: row.1.max(0) as u64,
                    unlocks,
                    plays,
                    spell_points,
                };
            }
            return CharacterSheet::default();
        }
        self.mem
            .lock()
            .unwrap()
            .get(subject)
            .cloned()
            .unwrap_or_default()
    }

    /// #216: every durable sheet, for boot-time rehydration of the live
    /// progression store. Postgres-backed when configured; memory otherwise.
    pub async fn all(&self) -> Vec<(String, u64, u32, std::collections::HashMap<String, u32>)> {
        if let Some(pool) = &self.pool {
            match sqlx::query_as::<
                _,
                (String, i64, i64, serde_json::Value, serde_json::Value),
            >(
                "SELECT subject, xp, level, unlocks, plays FROM character_sheet",
            )
            .fetch_all(pool)
            .await
            {
                Ok(rows) => rows
                    .into_iter()
                    .map(|(subject, xp, level, _, plays)| {
                        (
                            subject,
                            xp.max(0) as u64,
                            level.max(1) as u32,
                            serde_json::from_value(plays).unwrap_or_default(),
                        )
                    })
                    .collect(),
                Err(_) => Vec::new(),
            }
        } else {
            self.mem
                .lock()
                .unwrap()
                .iter()
                .map(|(s, sheet)| {
                    (
                        s.clone(),
                        sheet.xp,
                        sheet.level,
                        sheet.plays.clone(),
                    )
                })
                .collect()
        }
    }

    /// Persist a sheet (upsert).
    pub async fn save(&self, subject: &str, sheet: &CharacterSheet) {
        if let Some(pool) = &self.pool {
            let unlocks = serde_json::to_value(&sheet.unlocks).unwrap_or_default();
            let plays = serde_json::to_value(&sheet.plays).unwrap_or_default();
            let _ = sqlx::query(
                "INSERT INTO character_sheet (subject, level, xp, unlocks, plays, spell_points, updated) \
                 VALUES ($1, $2, $3, $4, $5, $6, now()) \
                 ON CONFLICT (subject) DO UPDATE \
                 SET level = EXCLUDED.level, xp = EXCLUDED.xp, \
                     unlocks = EXCLUDED.unlocks, plays = EXCLUDED.plays, \
                     spell_points = EXCLUDED.spell_points, updated = now()",
            )
            .bind(subject)
            .bind(sheet.level as i64)
            .bind(sheet.xp as i64)
            .bind(unlocks)
            .bind(plays)
            .bind(serde_json::to_value(&sheet.spell_points).unwrap_or_default())
            .execute(pool)
            .await;
        } else {
            self.mem
                .lock()
                .unwrap()
                .insert(subject.to_string(), sheet.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_curve_and_gains() {
        assert_eq!(xp_for_level(1), 0);
        assert_eq!(xp_for_level(2), 100);
        assert_eq!(xp_for_level(3), 300);

        let mut s = CharacterSheet::default();
        let gained = s.record_battle(BattleOutcome::Win, 2, 1);
        assert_eq!(gained, 1, "first win (120 xp) crosses into L2");
        assert_eq!(s.level, 2);
        assert_eq!(s.xp, 120);
    }

    /// #184 slice 1: the durable sheet curve and the core progression curve
    /// must be THE SAME FUNCTION — duplicate definitions caused #292.
    #[test]
    fn sheet_curve_matches_progression_curve() {
        for level in 1..=60 {
            assert_eq!(
                xp_for_level(level),
                hakurei_core::progression::xp_to_reach(level),
                "curve divergence at level {level}"
            );
        }
    }

    #[test]
    fn kit_tier_progression() {
        let mut s = CharacterSheet::default();
        assert_eq!(s.kit_tier(), 1);
        s.level = 3;
        assert_eq!(s.kit_tier(), 2);
        s.level = 7;
        assert_eq!(s.kit_tier(), 3);
    }

    #[tokio::test]
    async fn memory_store_roundtrip() {
        let store = SheetStore::connect().await; // no DATABASE_URL in tests
        let mut sheet = store.load("alice").await;
        assert_eq!(sheet.level, 1);
        sheet.record_battle(BattleOutcome::Win, 0, 1);
        store.save("alice", &sheet).await;
        let reloaded = store.load("alice").await;
        assert_eq!(reloaded, sheet);
    }

    /// CI slice (#90): with DATABASE_URL set (Postgres service container from
    /// #105's workflow), the sheet survives a save/reload across connections.
    #[tokio::test]
    async fn postgres_roundtrip_when_configured() {
        if std::env::var("DATABASE_URL")
            .map(|u| u.is_empty())
            .unwrap_or(true)
        {
            eprintln!("DATABASE_URL unset; skipping");
            return;
        }
        let store = SheetStore::connect().await;
        let mut sheet = store.load("ci-subject").await;
        sheet.record_battle(BattleOutcome::Win, 2, 1);
        store.save("ci-subject", &sheet).await;
        drop(store);

        // Fresh connection proves it left process memory.
        let store2 = SheetStore::connect().await;
        let reloaded = store2.load("ci-subject").await;
        assert_eq!(reloaded, sheet);
    }
}
