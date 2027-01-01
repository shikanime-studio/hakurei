//! The newspaper that the tengu print once a week, and the donation box of the
//! shrine, whose most generous visitors are in it (docs/design/gdd.md, "Economy
//! and social life").
//!
//! It names who won and who gave, never who lost. Issue `n` is about week `n` and
//! comes out when that week is over.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hakurei_content::OFFERING;
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

use crate::bags::BagStore;

pub(crate) const DAY: u64 = 24 * 60 * 60;

/// Monday, 28 December 2026: the day on which week 1 began.
const FIRST_DAY: u64 = 20_815;

/// How many names or duels are in one column.
const COLUMN: i64 = 3;

/// The week of a moment. Weeks begin on Monday at midnight UTC.
pub fn week(now: SystemTime) -> i64 {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let day = since.as_secs() / DAY;
    (day.saturating_sub(FIRST_DAY) / 7 + 1) as i64
}

/// How long the week of a moment still lasts.
pub fn left_of_week(now: SystemTime) -> Duration {
    let next = (FIRST_DAY + week(now) as u64 * 7) * DAY;
    let next = UNIX_EPOCH + Duration::from_secs(next);
    next.duration_since(now).unwrap_or(Duration::ZERO)
}

/// This week, which the next issue is about.
pub fn this_week() -> i64 {
    week(SystemTime::now())
}

/// A duel that nobody had won before, and the numbers of those who did.
pub type FirstWin = (String, Vec<i64>);

/// A scenario, and how many of its duels were won and lost.
pub type DuelCount = (String, i64, i64);

/// What happened in one week.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Issue {
    pub first_wins: Vec<FirstWin>,
    /// The duels that were lost most often.
    pub hardest: Vec<DuelCount>,
    pub duels: i64,
    /// The players who gave most, and how much.
    pub donors: Vec<(i64, i64)>,
    pub offerings: i64,
}

#[derive(Clone, Default)]
pub struct NewsStore {
    pool: Option<Pool>,
}

impl NewsStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    /// Note how a duel ended, in the transaction that ends it. `winners` are
    /// sign-in subjects, and nobody if it was lost.
    pub(crate) async fn note_duel(
        db: &mut PgConnection,
        week: i64,
        scenario: &str,
        winners: &[&str],
    ) -> Result<(), sqlx::Error> {
        let won = !winners.is_empty();
        sqlx::query(
            "INSERT INTO duel_count (week, scenario, won, lost) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (week, scenario) DO UPDATE SET \
             won = duel_count.won + EXCLUDED.won, lost = duel_count.lost + EXCLUDED.lost",
        )
        .bind(week)
        .bind(scenario)
        .bind(i64::from(won))
        .bind(i64::from(!won))
        .execute(&mut *db)
        .await?;
        if won {
            sqlx::query(
                "INSERT INTO first_win (scenario, week, winners) \
                 SELECT $1, $2, array_agg(number ORDER BY number) FROM account \
                 WHERE subject = ANY($3) HAVING count(*) > 0 ON CONFLICT (scenario) DO NOTHING",
            )
            .bind(scenario)
            .bind(week)
            .bind(winners)
            .execute(db)
            .await?;
        }
        Ok(())
    }

    /// Move offerings from a bag into the donation box. Returns how many the
    /// player has given in that week, or nothing if they have fewer.
    pub async fn donate(
        &self,
        week: i64,
        (subject, player): (&str, i64),
        offerings: u32,
    ) -> Result<Option<i64>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let mut tx = pool.begin().await?;
        if !BagStore::take(&mut tx, subject, OFFERING, offerings).await? {
            return Ok(None);
        }
        let given = sqlx::query_scalar(
            "INSERT INTO donation (week, player, offerings) VALUES ($1, $2, $3) \
             ON CONFLICT (week, player) DO UPDATE SET \
             offerings = donation.offerings + EXCLUDED.offerings RETURNING offerings",
        )
        .bind(week)
        .bind(player)
        .bind(i64::from(offerings))
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(given))
    }

    pub async fn read(&self, week: i64) -> Result<Issue, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Issue::default());
        };
        let first_wins =
            sqlx::query_as("SELECT scenario, winners FROM first_win WHERE week = $1 ORDER BY 1")
                .bind(week)
                .fetch_all(pool)
                .await?;
        let hardest = sqlx::query_as(
            "SELECT scenario, won, lost FROM duel_count WHERE week = $1 AND lost > 0 \
             ORDER BY lost DESC, won, scenario LIMIT $2",
        )
        .bind(week)
        .bind(COLUMN)
        .fetch_all(pool)
        .await?;
        let duels = sqlx::query_scalar(
            "SELECT coalesce(sum(won + lost), 0)::bigint FROM duel_count WHERE week = $1",
        )
        .bind(week)
        .fetch_one(pool)
        .await?;
        let donors = sqlx::query_as(
            "SELECT player, offerings FROM donation WHERE week = $1 \
             ORDER BY offerings DESC, player LIMIT $2",
        )
        .bind(week)
        .bind(COLUMN)
        .fetch_all(pool)
        .await?;
        let offerings = sqlx::query_scalar(
            "SELECT coalesce(sum(offerings), 0)::bigint FROM donation WHERE week = $1",
        )
        .bind(week)
        .fetch_one(pool)
        .await?;
        Ok(Issue {
            first_wins,
            hardest,
            duels,
            donors,
            offerings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_begins_on_monday() {
        let at = |day: u64, second: u64| {
            week(UNIX_EPOCH + Duration::from_secs((FIRST_DAY + day) * DAY + second))
        };
        assert_eq!(at(0, 0), 1);
        assert_eq!(at(6, DAY - 1), 1);
        assert_eq!(at(7, 0), 2);
        assert_eq!(week(UNIX_EPOCH), 1, "a wrong clock");
        let friday = UNIX_EPOCH + Duration::from_secs((FIRST_DAY + 4) * DAY);
        assert_eq!(left_of_week(friday), Duration::from_secs(3 * DAY));
    }
}
