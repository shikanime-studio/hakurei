//! Ranked duels: who waits for one, and how good everybody is
//! (docs/design/gdd.md, "Ranked duels").

use std::collections::BTreeMap;
use std::time::Duration;

use hakurei_content::{FIRST_RATING, RANKED_PAIR_A_DAY, rating_change};
use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

/// How long somebody waits for an opponent.
pub const RANKED_WAIT: Duration = Duration::from_secs(180);
/// Nobody is sent to somebody who stops waiting in this time.
const TOO_LATE: Duration = Duration::from_secs(5);
/// Held while a player begins to wait, so that two who come at the same moment
/// find each other.
const LOCK: i64 = 0x7261_6e6b;
/// How many players the list of the best has.
const BEST: i64 = 10;

/// How good a player is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::FromRow)]
pub struct Record {
    pub player: i64,
    pub rating: i32,
    pub won: i64,
    pub lost: i64,
    pub drawn: i64,
}

#[derive(Clone, Default)]
pub struct RankStore {
    pool: Option<Pool>,
}

/// The battle of the waiting player who is nearest in rating. Nobody meets a
/// player whom they block, or who blocks them.
async fn waiting(db: &mut PgConnection, player: i64) -> Result<Option<u64>, sqlx::Error> {
    let battle: Option<i64> = sqlx::query_scalar(
        "SELECT battle FROM ranked_wait w LEFT JOIN rank ON rank.player = w.player \
         WHERE w.player <> $1 AND since > now() - $2 * interval '1 second' \
         AND NOT EXISTS (SELECT 1 FROM block b WHERE (b.player, b.blocked) \
         IN ((w.player, $1), ($1, w.player))) \
         ORDER BY abs(coalesce(rating, $3) \
         - coalesce((SELECT rating FROM rank WHERE player = $1), $3)), since LIMIT 1",
    )
    .bind(player)
    .bind((RANKED_WAIT - TOO_LATE).as_secs_f64())
    .bind(FIRST_RATING)
    .fetch_optional(db)
    .await?;
    Ok(battle.map(|battle| battle as u64))
}

impl RankStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    /// The battle in which somebody waits for a player like this one.
    pub async fn waiting(&self, player: i64) -> Result<Option<u64>, sqlx::Error> {
        match &self.pool {
            Some(pool) => waiting(&mut *pool.acquire().await?, player).await,
            None => Ok(None),
        }
    }

    /// Let the player wait in their new battle, in the transaction that creates
    /// it. False if they can play with somebody who waits already.
    pub(crate) async fn wait(
        db: &mut PgConnection,
        player: i64,
        battle: u64,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(LOCK)
            .execute(&mut *db)
            .await?;
        if waiting(&mut *db, player).await?.is_some() {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO ranked_wait (player, battle) VALUES ($1, $2) \
             ON CONFLICT (player) DO UPDATE SET battle = EXCLUDED.battle, since = now()",
        )
        .bind(player)
        .bind(battle as i64)
        .execute(db)
        .await?;
        Ok(true)
    }

    /// Nobody waits in this battle any more.
    pub(crate) async fn stop_waiting(
        db: &mut PgConnection,
        battle: u64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM ranked_wait WHERE battle = $1")
            .bind(battle as i64)
            .execute(db)
            .await?;
        Ok(())
    }

    /// Change the ratings of two players, in the transaction that ends their duel.
    /// `results` are by sign-in subject.
    pub(crate) async fn settle(
        db: &mut PgConnection,
        battle: u64,
        results: &BTreeMap<String, BattleOutcome>,
    ) -> Result<(), sqlx::Error> {
        let subjects: Vec<&str> = results.keys().map(String::as_str).collect();
        // In the order of their numbers, in which every duel locks their rows.
        let players: Vec<(i64, String)> = sqlx::query_as(
            "SELECT number, subject FROM account WHERE subject = ANY($1) ORDER BY number",
        )
        .bind(subjects)
        .fetch_all(&mut *db)
        .await?;
        let [(one, subject), (other, _)] = players.as_slice() else {
            return Ok(());
        };
        let mut ratings = Vec::new();
        for player in [one, other] {
            let rating: i32 = sqlx::query_scalar(
                "INSERT INTO rank (player, rating) VALUES ($1, $2) \
                 ON CONFLICT (player) DO UPDATE SET rating = rank.rating RETURNING rating",
            )
            .bind(player)
            .bind(FIRST_RATING)
            .fetch_one(&mut *db)
            .await?;
            ratings.push(rating);
        }
        // Their rows are locked, so no other duel of the two is counted now.
        let before: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ranked_duel \
             WHERE one = $1 AND other = $2 AND ended > now() - interval '1 day'",
        )
        .bind(one)
        .bind(other)
        .fetch_one(&mut *db)
        .await?;
        sqlx::query("INSERT INTO ranked_duel (battle, one, other) VALUES ($1, $2, $3)")
            .bind(battle as i64)
            .bind(one)
            .bind(other)
            .execute(&mut *db)
            .await?;
        if before >= RANKED_PAIR_A_DAY {
            return Ok(());
        }
        let score = match results[subject].outcome {
            Outcome::Win => 1.0,
            Outcome::Draw => 0.5,
            Outcome::Loss => 0.0,
        };
        let change = rating_change(ratings[0], ratings[1], score);
        for (player, score, change) in [(one, score, change), (other, 1.0 - score, -change)] {
            sqlx::query(
                "UPDATE rank SET rating = rating + $2, won = won + $3, lost = lost + $4, \
                 drawn = drawn + $5 WHERE player = $1",
            )
            .bind(player)
            .bind(change)
            .bind(i64::from(score == 1.0))
            .bind(i64::from(score == 0.0))
            .bind(i64::from(score == 0.5))
            .execute(&mut *db)
            .await?;
        }
        Ok(())
    }

    /// The record of a player, and how many are better. Nothing before their
    /// first ranked duel.
    pub async fn record(&self, player: i64) -> Result<Option<(Record, i64)>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let record: Option<Record> =
            sqlx::query_as("SELECT player, rating, won, lost, drawn FROM rank WHERE player = $1")
                .bind(player)
                .fetch_optional(pool)
                .await?;
        let Some(record) = record else {
            return Ok(None);
        };
        let better = sqlx::query_scalar("SELECT count(*) FROM rank WHERE rating > $1")
            .bind(record.rating)
            .fetch_one(pool)
            .await?;
        Ok(Some((record, better)))
    }

    /// The best players, the best first.
    pub async fn best(&self) -> Result<Vec<Record>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Vec::new());
        };
        sqlx::query_as(
            "SELECT player, rating, won, lost, drawn FROM rank \
             ORDER BY rating DESC, player LIMIT $1",
        )
        .bind(BEST)
        .fetch_all(pool)
        .await
    }
}
