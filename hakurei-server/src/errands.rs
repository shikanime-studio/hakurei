//! What each player has done today for the people of Gensokyo (docs/design/gdd.md,
//! "Errands"). What they ask for follows from the day.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hakurei_content::{Errand, OFFERING, Task};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

use crate::bags::BagStore;
use crate::contests::ContestStore;
use crate::news::{self, DAY};

/// The day of a moment, in UTC.
pub fn day(now: SystemTime) -> i64 {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    (since.as_secs() / DAY) as i64
}

/// How long the day of a moment still lasts.
pub fn left_of_day(now: SystemTime) -> Duration {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    Duration::from_secs(DAY - since.as_secs() % DAY)
}

/// What came of an attempt to finish an errand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finished {
    Yes,
    /// The bag lacks what they asked for.
    Lacking,
    /// It was done before, or the player does not carry the message.
    NotOpen,
}

#[derive(Clone, Default)]
pub struct ErrandStore {
    pool: Option<Pool>,
}

/// Take what the errand needs out of the bag and put its offerings in. False if
/// the bag lacks something.
async fn exchange(
    db: &mut PgConnection,
    subject: &str,
    errand: &Errand,
) -> Result<bool, sqlx::Error> {
    let offerings = errand.offerings();
    let Task::Bring(item, count) = errand.task else {
        BagStore::put(db, subject, OFFERING, offerings).await?;
        return Ok(true);
    };
    // Every bag is changed in the order of its items.
    if item < OFFERING {
        let there = BagStore::take(&mut *db, subject, item, count).await?;
        BagStore::put(db, subject, OFFERING, offerings).await?;
        return Ok(there);
    }
    BagStore::put(&mut *db, subject, OFFERING, offerings).await?;
    BagStore::take(db, subject, item, count).await
}

impl ErrandStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    /// Whether there is a database that keeps what players did.
    pub fn remembers(&self) -> bool {
        self.pool.is_some()
    }

    /// The errands that a player has begun on a day, and whether each is done.
    pub async fn of(&self, day: i64, player: i64) -> Result<HashMap<String, bool>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(HashMap::new());
        };
        let rows: Vec<(String, bool)> =
            sqlx::query_as("SELECT errand, done FROM errand WHERE day = $1 AND player = $2")
                .bind(day)
                .bind(player)
                .fetch_all(pool)
                .await?;
        Ok(rows.into_iter().collect())
    }

    /// Give the player a message to carry. False if they had it before.
    pub async fn take(&self, day: i64, player: i64, errand: &Errand) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(false);
        };
        let taken = sqlx::query(
            "INSERT INTO errand (day, player, errand, done) VALUES ($1, $2, $3, false) \
             ON CONFLICT DO NOTHING",
        )
        .bind(day)
        .bind(player)
        .bind(errand.id)
        .execute(pool)
        .await?;
        Ok(taken.rows_affected() > 0)
    }

    /// Finish an errand: hand over what it needs and get the offerings. If it was
    /// asked for in the contested region `faith`, the player's side earns faith.
    pub async fn finish(
        &self,
        day: i64,
        (subject, player): (&str, i64),
        errand: &Errand,
        faith: Option<&str>,
    ) -> Result<Finished, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Finished::NotOpen);
        };
        let mut tx = pool.begin().await?;
        // The bag first, as at the end of a duel.
        let there = exchange(&mut tx, subject, errand).await?;
        let sql = match errand.task {
            Task::Bring(..) => {
                "INSERT INTO errand (day, player, errand, done) VALUES ($1, $2, $3, true) \
                 ON CONFLICT DO NOTHING"
            }
            Task::Tell(_) => {
                "UPDATE errand SET done = true \
                 WHERE day = $1 AND player = $2 AND errand = $3 AND NOT done"
            }
        };
        let done = sqlx::query(sql)
            .bind(day)
            .bind(player)
            .bind(errand.id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Ok(Finished::NotOpen);
        }
        if !there {
            return Ok(Finished::Lacking);
        }
        if let Some(zone) = faith {
            ContestStore::credit(&mut tx, news::this_week(), zone, &[subject]).await?;
        }
        tx.commit().await?;
        Ok(Finished::Yes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_end_at_midnight() {
        let at = |seconds| UNIX_EPOCH + Duration::from_secs(seconds);
        assert_eq!((day(at(0)), day(at(DAY - 1)), day(at(DAY))), (0, 0, 1));
        assert_eq!(left_of_day(at(DAY - 1)), Duration::from_secs(1));
        assert_eq!(left_of_day(at(DAY)), Duration::from_secs(DAY));
    }
}
