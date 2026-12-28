//! Saved battles (ADR-004): one `battle` row each.

use std::collections::{BTreeMap, HashMap, HashSet};

use hakurei_core::progression::{BattleOutcome, Outcome};
use sqlx::PgPool;
use sqlx::types::Json;

use crate::battle::{Battle, BattleState};
use crate::locations::{LocationStore, Spot};
use crate::sheet::SheetStore;
use crate::story::StoryStore;
use hakurei_core::world::World;

/// Who else than before is in a battle once it is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Company<'a> {
    Same,
    /// This subject joins its creator, and is tied to it from now on.
    Joins(&'a str),
    /// This subject gives up, and the others play on.
    Leaves(&'a str),
}

#[derive(Debug)]
pub enum StoreError {
    /// The player is in another battle, or not where it starts.
    Engaged,
    /// Another server has claimed or saved the battle since.
    Conflict,
    /// The database failed, or the row could not be read back (issue #106).
    Database(sqlx::Error),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Engaged => write!(f, "the player is elsewhere"),
            Self::Conflict => write!(f, "another server owns the battle"),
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

/// The story step that this result wins. A battle fought outside the story wins
/// none, even with the same opponents.
fn won_step<'a>(battle: &'a Battle, outcome: &BattleOutcome) -> Option<&'a str> {
    let step = battle.state.story_step.as_deref()?;
    (outcome.outcome == Outcome::Win).then_some(step)
}

/// Without a pool, battles live only in their actors and results go to the
/// in-memory stores.
#[derive(Clone)]
pub struct BattleStore {
    pool: Option<PgPool>,
    sheets: SheetStore,
    story: StoryStore,
    locations: LocationStore,
}

impl BattleStore {
    pub fn new(
        pool: Option<PgPool>,
        sheets: SheetStore,
        story: StoryStore,
        locations: LocationStore,
    ) -> Self {
        Self {
            pool,
            sheets,
            story,
            locations,
        }
    }

    /// Save a new battle at revision 0, claimed by the caller. `at` is
    /// the place in the world that its creator is tied to.
    pub async fn create(
        &self,
        id: u64,
        claim: i64,
        battle: &Battle,
        at: Option<Spot>,
    ) -> Result<(), StoreError> {
        if let Some(pool) = &self.pool {
            let mut tx = pool.begin().await?;
            sqlx::query(
                "INSERT INTO battle (id, claim, revision, start, state) VALUES ($1, $2, 0, $3, $4)",
            )
            .bind(id as i64)
            .bind(claim)
            .bind(Json(&battle.start))
            .bind(Json(&battle.state))
            .execute(&mut *tx)
            .await?;
            if let Some(at) = at
                && !LocationStore::engage(&mut tx, &battle.state.creator, at, id).await?
            {
                return Err(StoreError::Engaged);
            }
            tx.commit().await?;
        }
        Ok(())
    }

    /// Load the battle and become its owner. Raising the revision locks the
    /// previous owner out: none of its later saves can succeed.
    pub async fn claim(&self, id: u64, claim: i64) -> Result<Option<(Battle, u64)>, StoreError> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let row: Option<(i64, Json<World>, Json<BattleState>)> = sqlx::query_as(
            "UPDATE battle SET claim = $2, revision = revision + 1, updated = now() \
                 WHERE id = $1 RETURNING revision, start, state",
        )
        .bind(id as i64)
        .bind(claim)
        .fetch_optional(pool)
        .await?;
        Ok(row
            .map(|(revision, Json(start), Json(state))| (Battle { start, state }, revision as u64)))
    }

    /// Replace revision `revision` of a battle. When the save ends the battle,
    /// `results` are credited in the same transaction, so a player is paid,
    /// free to walk again, and at the shrine after a defeat, exactly when the end
    /// of the battle is on record.
    pub async fn save(
        &self,
        id: u64,
        revision: u64,
        battle: &Battle,
        start_changed: bool,
        results: BTreeMap<String, BattleOutcome>,
        company: Company<'_>,
    ) -> Result<(), StoreError> {
        let Some(pool) = &self.pool else {
            for (subject, outcome) in &results {
                self.sheets.credit_in_memory(subject, outcome);
                if let Some(step) = won_step(battle, outcome) {
                    self.story.credit_in_memory(subject, step);
                }
                if outcome.outcome == Outcome::Loss {
                    self.locations.retreat_in_memory(subject);
                }
            }
            return Ok(());
        };
        let save = sqlx::query(
            "UPDATE battle SET revision = revision + 1, state = $3, \
             start = COALESCE($4, start), updated = now() \
             WHERE id = $1 AND revision = $2",
        )
        .bind(id as i64)
        .bind(revision as i64)
        .bind(Json(&battle.state))
        .bind(start_changed.then_some(Json(&battle.start)));
        if results.is_empty() && company == Company::Same {
            // Nearly every save. Without a transaction it is one round trip.
            return match save.execute(pool).await?.rows_affected() {
                0 => Err(StoreError::Conflict),
                _ => Ok(()),
            };
        }
        let mut tx = pool.begin().await?;
        if save.execute(&mut *tx).await?.rows_affected() == 0 {
            return Err(StoreError::Conflict);
        }
        match company {
            Company::Same => {}
            Company::Joins(subject) => {
                let creator = &battle.state.creator;
                if !LocationStore::join(&mut tx, subject, creator, id).await? {
                    return Err(StoreError::Engaged);
                }
            }
            Company::Leaves(subject) => {
                LocationStore::release(&mut tx, subject, id, true).await?;
            }
        }
        // Ordered by subject, so two battles that end together lock the rows
        // they share in the same order.
        for (subject, outcome) in &results {
            SheetStore::credit(&mut tx, subject, outcome).await?;
            if let Some(step) = won_step(battle, outcome) {
                StoryStore::credit(&mut tx, subject, step).await?;
            }
            let lost = outcome.outcome == Outcome::Loss;
            LocationStore::release(&mut tx, subject, id, lost).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The state of a battle, if it waits for the group of its creator.
    pub async fn waiting(&self, id: u64) -> Result<Option<BattleState>, StoreError> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let state: Option<Json<BattleState>> = sqlx::query_scalar(
            "SELECT state FROM battle WHERE id = $1 AND (state ->> 'waiting')::boolean",
        )
        .bind(id as i64)
        .fetch_optional(pool)
        .await?;
        Ok(state.map(|Json(state)| state))
    }

    /// Which of these claims another server has replaced, or whose battle was
    /// given up.
    pub async fn lost(&self, claims: &HashMap<u64, i64>) -> Result<HashSet<u64>, StoreError> {
        let Some(pool) = &self.pool else {
            return Ok(HashSet::new());
        };
        let (ids, claims): (Vec<i64>, Vec<i64>) = claims
            .iter()
            .map(|(id, claim)| (*id as i64, *claim))
            .unzip();
        let lost: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM UNNEST($1::bigint[], $2::bigint[]) AS mine (id, claim) \
             LEFT JOIN battle USING (id) WHERE battle.claim IS DISTINCT FROM mine.claim",
        )
        .bind(ids)
        .bind(claims)
        .fetch_all(pool)
        .await?;
        Ok(lost.into_iter().map(|id| id as u64).collect())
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
