//! Character sheets (#79/#90): account-level progression per session subject.
//!
//! The sheet (level, xp, unlocked spellcards) configures how a subject's
//! entities spawn; it is NOT part of the authoritative sim. Sheets live in
//! Postgres, or in memory when the server runs without a database.

use hakurei_core::progression::{self, BattleOutcome};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;
use sqlx::types::Json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// One subject's progression state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSheet {
    pub level: u32,
    pub xp: u64,
    /// #216: per-scenario play counts (the anti-farm decay state). Persisted
    /// so a restart cannot reset diminishing grants and reopen farm routes.
    pub plays: HashMap<String, u32>,
    /// Recent losses per scenario, which make its enemies easier.
    pub losses: HashMap<String, u32>,
    /// #183 slice 1: spell-point builds of all characters (card name ->
    /// invested points). Persisted; empty map = uninvested default build.
    pub spell_points: HashMap<String, u32>,
}

impl Default for CharacterSheet {
    fn default() -> Self {
        Self {
            level: 1,
            xp: 0,
            plays: HashMap::new(),
            losses: HashMap::new(),
            spell_points: HashMap::new(),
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
    /// Record one battle result under the core XP rules. Returns the XP
    /// granted and the levels gained. If it `earns` nothing, it also does not
    /// make the next grant smaller.
    pub fn record_battle(&mut self, outcome: &BattleOutcome, earns: bool) -> (u64, u32) {
        let plays = (!earns).then(|| self.plays.clone());
        let mut sheet = progression::CharacterSheet {
            subject: String::new(),
            xp: self.xp,
            level: self.level,
            scenario_plays: std::mem::take(&mut self.plays),
            scenario_losses: std::mem::take(&mut self.losses),
        };
        let gained = progression::record_battle(&mut sheet, outcome);
        self.losses = sheet.scenario_losses;
        if let Some(plays) = plays {
            self.plays = plays;
            return (0, 0);
        }
        self.xp = sheet.xp;
        self.level = sheet.level;
        self.plays = sheet.scenario_plays;
        gained
    }

    /// The effective kit tier for spawning: level gates which class cards are
    /// available (L1: first card only, L3: first two, L5+: all). Efficiency
    /// upgrades, never raw damage inflation (#80 balance rule).
    /// #401: the mapping lives in core (`kit_tier_for_level`) so the desktop
    /// deck picker derives the same cap from `GetProgress` the server spawns with.
    pub fn kit_tier(&self) -> usize {
        hakurei_core::progression::kit_tier_for_level(self.level)
    }
}

/// Sheets by subject. A sheet row needs its account row first, which joining a
/// battle creates.
#[derive(Clone, Default)]
pub struct SheetStore {
    mem: Arc<Mutex<HashMap<String, CharacterSheet>>>,
    pool: Option<Pool>,
}

type SheetRow = (
    i64,
    i64,
    Json<HashMap<String, u32>>,
    Json<HashMap<String, u32>>,
    Json<HashMap<String, u32>>,
);

impl SheetStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// The subject's sheet, or a fresh one for a new subject.
    pub async fn load(&self, subject: &str) -> Result<CharacterSheet, sqlx::Error> {
        match &self.pool {
            Some(pool) => Self::read(&mut *pool.acquire().await?, subject).await,
            None => Ok(self
                .mem
                .lock()
                .unwrap()
                .get(subject)
                .cloned()
                .unwrap_or_default()),
        }
    }

    /// The levels of those of the subjects who have a sheet.
    pub async fn levels(&self, subjects: &[String]) -> Result<HashMap<String, u32>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let level = |s: &String| Some((s.clone(), mem.get(s)?.level));
            return Ok(subjects.iter().filter_map(level).collect());
        };
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT subject, level FROM character_sheet WHERE subject = ANY($1)")
                .bind(subjects)
                .fetch_all(pool)
                .await?;
        let level = |(subject, level)| (subject, level as u32);
        Ok(rows.into_iter().map(level).collect())
    }

    /// Replace the whole sheet.
    pub async fn save(&self, subject: &str, sheet: &CharacterSheet) -> Result<(), sqlx::Error> {
        match &self.pool {
            Some(pool) => Self::write(&mut *pool.acquire().await?, subject, sheet).await,
            None => {
                self.mem
                    .lock()
                    .unwrap()
                    .insert(subject.to_string(), sheet.clone());
                Ok(())
            }
        }
    }

    /// Replace the build of the character who owns `cards` and nothing else, so
    /// that it cannot undo XP credited at the same time.
    pub async fn save_build(
        &self,
        subject: &str,
        cards: &[String],
        build: &HashMap<String, u32>,
    ) -> Result<(), sqlx::Error> {
        match &self.pool {
            Some(pool) => {
                sqlx::query(
                    "INSERT INTO character_sheet (subject, spell_points) VALUES ($1, $2) \
                     ON CONFLICT (subject) DO UPDATE \
                     SET spell_points = (character_sheet.spell_points - $3::text[]) \
                         || EXCLUDED.spell_points, updated = now()",
                )
                .bind(subject)
                .bind(Json(build))
                .bind(cards)
                .execute(pool)
                .await?;
            }
            None => {
                let mut mem = self.mem.lock().unwrap();
                let saved = &mut mem.entry(subject.to_string()).or_default().spell_points;
                saved.retain(|card, _| !cards.contains(card));
                saved.extend(build.clone());
            }
        }
        Ok(())
    }

    /// Credit a battle result inside the caller's transaction.
    pub(crate) async fn credit(
        tx: &mut PgConnection,
        subject: &str,
        outcome: &BattleOutcome,
        earns: bool,
    ) -> Result<(), sqlx::Error> {
        // Make sure there is a row to lock before reading it.
        sqlx::query(
            "INSERT INTO character_sheet (subject) VALUES ($1) \
             ON CONFLICT (subject) DO UPDATE SET updated = now()",
        )
        .bind(subject)
        .execute(&mut *tx)
        .await?;
        let mut sheet = Self::read(tx, subject).await?;
        sheet.record_battle(outcome, earns);
        Self::write(tx, subject, &sheet).await
    }

    pub(crate) fn credit_in_memory(&self, subject: &str, outcome: &BattleOutcome, earns: bool) {
        self.mem
            .lock()
            .unwrap()
            .entry(subject.to_string())
            .or_default()
            .record_battle(outcome, earns);
    }

    async fn read(db: &mut PgConnection, subject: &str) -> Result<CharacterSheet, sqlx::Error> {
        let row: Option<SheetRow> = sqlx::query_as(
            "SELECT level, xp, plays, losses, spell_points FROM character_sheet \
             WHERE subject = $1",
        )
        .bind(subject)
        .fetch_optional(db)
        .await?;
        Ok(
            row.map_or_else(CharacterSheet::default, |row| CharacterSheet {
                level: row.0 as u32,
                xp: row.1 as u64,
                plays: row.2.0,
                losses: row.3.0,
                spell_points: row.4.0,
            }),
        )
    }

    async fn write(
        db: &mut PgConnection,
        subject: &str,
        sheet: &CharacterSheet,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO character_sheet (subject, level, xp, plays, losses, spell_points) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (subject) DO UPDATE \
             SET level = EXCLUDED.level, xp = EXCLUDED.xp, plays = EXCLUDED.plays, \
                 losses = EXCLUDED.losses, spell_points = EXCLUDED.spell_points, \
                 updated = now()",
        )
        .bind(subject)
        .bind(i64::from(sheet.level))
        .bind(sheet.xp as i64)
        .bind(Json(&sheet.plays))
        .bind(Json(&sheet.losses))
        .bind(Json(&sheet.spell_points))
        .execute(db)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win() -> BattleOutcome {
        BattleOutcome {
            outcome: progression::Outcome::Win,
            scenario: "skirmish".into(),
        }
    }

    #[test]
    fn level_curve_and_gains() {
        assert_eq!(xp_for_level(1), 0);
        assert_eq!(xp_for_level(2), 100);
        assert_eq!(xp_for_level(3), 300);

        let mut s = CharacterSheet::default();
        assert_eq!(
            s.record_battle(&win(), true),
            (100, 1),
            "first win reaches L2"
        );
        assert_eq!(s.level, 2);
        assert_eq!(s.plays["skirmish"], 1);

        let before = s.clone();
        assert_eq!(s.record_battle(&win(), false), (0, 0));
        assert_eq!((s.xp, s.level, s.plays), (before.xp, 2, before.plays));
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
    async fn new_build_keeps_the_xp() {
        let store = SheetStore::default();
        store.credit_in_memory("alice", &win(), true);
        let build = HashMap::from([("Dream Seal".to_string(), 3)]);
        store.save_build("alice", &[], &build).await.unwrap();
        let sheet = store.load("alice").await.unwrap();
        assert_eq!((sheet.xp, sheet.spell_points), (100, build));
    }
}
