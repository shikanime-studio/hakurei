//! Saved battles (ADR-004): one `battle` row each.

use std::collections::BTreeMap;

use hakurei_core::progression::BattleOutcome;
use sqlx::PgPool;
use sqlx::types::Json;

use crate::battle::{Battle, BattleState};
use crate::sheet::SheetStore;
use hakurei_core::world::World;

#[derive(Debug)]
pub enum StoreError {
    /// The row has moved past the revision the caller read.
    Conflict,
    /// The database failed, or the row could not be read back (issue #106).
    Database(sqlx::Error),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Conflict => write!(f, "the battle was saved by someone else"),
            Self::Database(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<sqlx::Error> for StoreError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

/// Without a pool, battles live only in their actors and results go to the
/// in-memory sheets.
#[derive(Clone)]
pub struct BattleStore {
    pool: Option<PgPool>,
    sheets: SheetStore,
}

impl BattleStore {
    pub fn new(pool: Option<PgPool>, sheets: SheetStore) -> Self {
        Self { pool, sheets }
    }

    /// Save a new battle at revision 0.
    pub async fn create(&self, id: u64, battle: &Battle) -> Result<(), StoreError> {
        if let Some(pool) = &self.pool {
            sqlx::query("INSERT INTO battle (id, revision, start, state) VALUES ($1, 0, $2, $3)")
                .bind(id as i64)
                .bind(Json(&battle.start))
                .bind(Json(&battle.state))
                .execute(pool)
                .await?;
        }
        Ok(())
    }

    /// The battle and its revision.
    pub async fn load(&self, id: u64) -> Result<Option<(Battle, u64)>, StoreError> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let row: Option<(i64, Json<World>, Json<BattleState>)> =
            sqlx::query_as("SELECT revision, start, state FROM battle WHERE id = $1")
                .bind(id as i64)
                .fetch_optional(pool)
                .await?;
        Ok(row
            .map(|(revision, Json(start), Json(state))| (Battle { start, state }, revision as u64)))
    }

    /// Replace revision `revision` of a battle. When the save ends the battle,
    /// `results` are credited in the same transaction, so a player is paid
    /// exactly when the end of the battle is on record.
    pub async fn save(
        &self,
        id: u64,
        revision: u64,
        battle: &Battle,
        start_changed: bool,
        results: BTreeMap<String, BattleOutcome>,
    ) -> Result<(), StoreError> {
        let Some(pool) = &self.pool else {
            for (subject, outcome) in &results {
                self.sheets.credit_in_memory(subject, outcome);
            }
            return Ok(());
        };
        let mut tx = pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE battle SET revision = revision + 1, state = $3, \
             start = COALESCE($4, start), updated = now() \
             WHERE id = $1 AND revision = $2",
        )
        .bind(id as i64)
        .bind(revision as i64)
        .bind(Json(&battle.state))
        .bind(start_changed.then_some(Json(&battle.start)))
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(StoreError::Conflict);
        }
        // Ordered by subject, so two battles that end together lock the sheets
        // they share in the same order.
        for (subject, outcome) in &results {
            SheetStore::credit(&mut tx, subject, outcome).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Delete battles nobody has touched for a week.
    pub async fn delete_abandoned(&self) -> Result<u64, StoreError> {
        let Some(pool) = &self.pool else {
            return Ok(0);
        };
        let done = sqlx::query("DELETE FROM battle WHERE updated < now() - interval '7 days'")
            .execute(pool)
            .await?;
        Ok(done.rows_affected())
    }
}
