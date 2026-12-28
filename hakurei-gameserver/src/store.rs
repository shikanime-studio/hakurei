//! Saved rooms (ADR-004): one row each.

use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Display};
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use sqlx::types::Json;

use crate::pg::within;
use crate::room::{Game, Room};

/// Longest wait for the database. Shorter than a server waits for another one
/// (`PEER_TIMEOUT`), so that the player hears what happened.
const ANSWER_FOR: Duration = Duration::from_secs(4);

#[derive(Debug)]
pub enum StoreError<E> {
    /// The game does not allow the change.
    Refused(E),
    /// Another server has claimed or saved the room since.
    Conflict,
    /// The database failed, or the row could not be read back (issue #106).
    Database(sqlx::Error),
}

impl<E: Display> Display for StoreError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(e) => e.fmt(f),
            Self::Conflict => write!(f, "another server owns the room"),
            Self::Database(e) => write!(f, "{e}"),
        }
    }
}

impl<E: Debug + Display> std::error::Error for StoreError<E> {}

impl<E> From<sqlx::Error> for StoreError<E> {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

type Result<T, G> = std::result::Result<T, StoreError<<G as Game>::Error>>;

/// Without a pool, rooms live only in memory, and only effects reach the game.
pub struct Store<G: Game> {
    pub(crate) game: Arc<G>,
    pool: Option<PgPool>,
}

impl<G: Game> Clone for Store<G> {
    fn clone(&self) -> Self {
        Self {
            game: self.game.clone(),
            pool: self.pool.clone(),
        }
    }
}

impl<G: Game> Store<G> {
    pub fn new(game: G, pool: Option<PgPool>) -> Self {
        Self {
            game: Arc::new(game),
            pool,
        }
    }

    /// Whether rooms outlive this server.
    pub(crate) fn is_lasting(&self) -> bool {
        self.pool.is_some()
    }

    /// Save a new room at revision 0, claimed by the caller.
    pub async fn create(
        &self,
        id: u64,
        claim: i64,
        room: &G::Room,
        effect: Option<&G::Effect>,
    ) -> Result<(), G> {
        within(ANSWER_FOR, self.insert(id, claim, room, effect)).await
    }

    async fn insert(
        &self,
        id: u64,
        claim: i64,
        room: &G::Room,
        effect: Option<&G::Effect>,
    ) -> Result<(), G> {
        let Some(pool) = &self.pool else {
            return self.settle_in_memory(id, room, effect).await;
        };
        let mut tx = pool.begin().await?;
        let insert = format!(
            "INSERT INTO {} (id, claim, revision, start, state) VALUES ($1, $2, 0, $3, $4)",
            G::Room::TABLE
        );
        sqlx::query(&insert)
            .bind(id as i64)
            .bind(claim)
            .bind(Json(room.setup()))
            .bind(Json(room.state()))
            .execute(&mut *tx)
            .await?;
        if let Some(effect) = effect {
            self.game.settle(id, room, effect, Some(&mut tx)).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Load the room and become its owner. Raising the revision locks the
    /// previous owner out: none of its later saves can succeed.
    pub async fn claim(&self, id: u64, claim: i64) -> Result<Option<(G::Room, u64)>, G> {
        self.load(id, claim, "").await
    }

    async fn load(&self, id: u64, claim: i64, only: &str) -> Result<Option<(G::Room, u64)>, G> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let update = format!(
            "UPDATE {} SET claim = $2, revision = revision + 1, updated = now() \
             WHERE id = $1 {only} RETURNING revision, start, state",
            G::Room::TABLE
        );
        type Row<R> = (i64, Json<<R as Room>::Setup>, Json<<R as Room>::State>);
        let load = sqlx::query_as(&update).bind(id as i64).bind(claim);
        let row: Option<Row<G::Room>> = within(ANSWER_FOR, load.fetch_optional(pool)).await?;
        Ok(row.map(|(revision, Json(setup), Json(state))| {
            (G::Room::restore(setup, state), revision as u64)
        }))
    }

    /// Load the room again after a failure, if `claim` is still its latest one.
    /// Raising the revision also stops a save of ours that is still on its way.
    pub async fn reclaim(&self, id: u64, claim: i64) -> Result<Option<(G::Room, u64)>, G> {
        self.load(id, claim, "AND claim = $2").await
    }

    /// Replace revision `revision` of a room, and settle the effect of the
    /// change in the same transaction.
    pub async fn save(
        &self,
        id: u64,
        revision: u64,
        room: &G::Room,
        setup_changed: bool,
        effect: Option<&G::Effect>,
    ) -> Result<(), G> {
        let update = self.update(id, revision, room, setup_changed, effect);
        within(ANSWER_FOR, update).await
    }

    async fn update(
        &self,
        id: u64,
        revision: u64,
        room: &G::Room,
        setup_changed: bool,
        effect: Option<&G::Effect>,
    ) -> Result<(), G> {
        let Some(pool) = &self.pool else {
            return self.settle_in_memory(id, room, effect).await;
        };
        let update = format!(
            "UPDATE {} SET revision = revision + 1, state = $3, \
             start = COALESCE($4, start), updated = now() \
             WHERE id = $1 AND revision = $2",
            G::Room::TABLE
        );
        let save = sqlx::query(&update)
            .bind(id as i64)
            .bind(revision as i64)
            .bind(Json(room.state()))
            .bind(setup_changed.then(|| Json(room.setup())));
        let Some(effect) = effect else {
            // Nearly every save. Without a transaction it is one round trip.
            return match save.execute(pool).await?.rows_affected() {
                0 => Err(StoreError::Conflict),
                _ => Ok(()),
            };
        };
        let mut tx = pool.begin().await?;
        if save.execute(&mut *tx).await?.rows_affected() == 0 {
            return Err(StoreError::Conflict);
        }
        self.game.settle(id, room, effect, Some(&mut tx)).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn settle_in_memory(
        &self,
        id: u64,
        room: &G::Room,
        effect: Option<&G::Effect>,
    ) -> Result<(), G> {
        match effect {
            Some(effect) => self.game.settle(id, room, effect, None).await,
            None => Ok(()),
        }
    }

    /// The saved state of a room, whoever owns it.
    pub async fn read(&self, id: u64) -> Result<Option<<G::Room as Room>::State>, G> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let select = format!("SELECT state FROM {} WHERE id = $1", G::Room::TABLE);
        let state = sqlx::query_scalar(&select).bind(id as i64);
        let state: Option<Json<_>> = within(ANSWER_FOR, state.fetch_optional(pool)).await?;
        Ok(state.map(|Json(state)| state))
    }

    /// Which of these claims another server has replaced, or whose room is
    /// gone.
    pub(crate) async fn lost(&self, claims: &HashMap<u64, i64>) -> Result<HashSet<u64>, G> {
        let Some(pool) = &self.pool else {
            return Ok(HashSet::new());
        };
        let (ids, claims): (Vec<i64>, Vec<i64>) = claims
            .iter()
            .map(|(id, claim)| (*id as i64, *claim))
            .unzip();
        let select = format!(
            "SELECT id FROM UNNEST($1::bigint[], $2::bigint[]) AS mine (id, claim) \
             LEFT JOIN {} AS room USING (id) WHERE room.claim IS DISTINCT FROM mine.claim",
            G::Room::TABLE
        );
        let lost = sqlx::query_scalar(&select).bind(ids).bind(claims);
        let lost: Vec<i64> = within(ANSWER_FOR, lost.fetch_all(pool)).await?;
        Ok(lost.into_iter().map(|id| id as u64).collect())
    }

    /// Delete rooms nobody has touched for a week.
    pub(crate) async fn delete_abandoned(&self) -> Result<u64, G> {
        let Some(pool) = &self.pool else {
            return Ok(0);
        };
        let delete = format!(
            "DELETE FROM {} WHERE updated < now() - interval '7 days'",
            G::Room::TABLE
        );
        Ok(sqlx::query(&delete).execute(pool).await?.rows_affected())
    }
}
