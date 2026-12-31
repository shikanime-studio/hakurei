//! The incidents that everybody ends together (docs/design/gdd.md, "The shared
//! incident"). Which one it is follows from the week, and how far everybody has
//! come from the duels that the newspaper counts, so there is nothing to start or
//! to end.

use hakurei_content::{FEAST_OFFERINGS, Incident, OFFERING, duels_to_end, incident_in};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

use crate::bags::BagStore;

/// How many of the busiest players the newspaper names.
const HELPERS: i64 = 3;

/// The incident of a week, and how far everybody has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Course {
    pub incident: &'static Incident,
    pub won: u64,
    pub goal: u64,
}

impl Course {
    pub fn over(&self) -> bool {
        self.won >= self.goal
    }
}

#[derive(Clone, Default)]
pub struct IncidentStore {
    pool: Option<Pool>,
}

async fn course(db: &mut PgConnection, week: i64) -> Result<Option<Course>, sqlx::Error> {
    let Some(incident) = incident_in(week) else {
        return Ok(None);
    };
    let (won, before): (i64, i64) = sqlx::query_as(
        "SELECT coalesce(sum(won) FILTER (WHERE week = $1), 0)::bigint, \
         coalesce(sum(won) FILTER (WHERE week = $1 - 1), 0)::bigint \
         FROM duel_count WHERE week IN ($1, $1 - 1)",
    )
    .bind(week)
    .fetch_one(db)
    .await?;
    Ok(Some(Course {
        incident,
        won: won as u64,
        goal: duels_to_end(before as u64),
    }))
}

impl IncidentStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    /// Note who won a duel against the incident of this week, if there is one, in
    /// the transaction that ends the duel and has counted it. `winners` are
    /// sign-in subjects.
    pub async fn credit(
        db: &mut PgConnection,
        week: i64,
        winners: &[&str],
    ) -> Result<(), sqlx::Error> {
        if winners.is_empty() {
            return Ok(());
        }
        // This duel is counted already, and may be the one that ends it.
        let open = course(&mut *db, week).await?;
        if !open.is_some_and(|course| course.won <= course.goal) {
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO incident_help (week, player, won) \
             SELECT $1, number, 1 FROM account WHERE subject = ANY($2) ORDER BY number \
             ON CONFLICT (week, player) DO UPDATE SET won = incident_help.won + 1",
        )
        .bind(week)
        .bind(winners)
        .execute(db)
        .await?;
        Ok(())
    }

    pub async fn course(&self, week: i64) -> Result<Option<Course>, sqlx::Error> {
        match &self.pool {
            Some(pool) => course(&mut *pool.acquire().await?, week).await,
            None => Ok(None),
        }
    }

    /// How many duels a player won against the incident, and whether they were at
    /// its feast.
    pub async fn help(&self, week: i64, player: i64) -> Result<(i64, bool), sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok((0, false));
        };
        let help = sqlx::query_as(
            "SELECT won, feasted FROM incident_help WHERE week = $1 AND player = $2",
        )
        .bind(week)
        .bind(player)
        .fetch_optional(pool)
        .await?;
        Ok(help.unwrap_or_default())
    }

    /// Give a player the offerings of the feast. False if they did not help, or
    /// have been there already.
    pub async fn feast(
        &self,
        week: i64,
        (subject, player): (&str, i64),
    ) -> Result<bool, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(false);
        };
        let mut tx = pool.begin().await?;
        // The bag first, as at the end of a duel.
        BagStore::put(&mut tx, subject, OFFERING, FEAST_OFFERINGS).await?;
        let there = sqlx::query(
            "UPDATE incident_help SET feasted = true \
             WHERE week = $1 AND player = $2 AND NOT feasted",
        )
        .bind(week)
        .bind(player)
        .execute(&mut *tx)
        .await?;
        if there.rows_affected() == 0 {
            return Ok(false);
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Who won most duels against the incident of a week, and how many.
    pub async fn helpers(&self, week: i64) -> Result<Vec<(i64, i64)>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Vec::new());
        };
        sqlx::query_as(
            "SELECT player, won FROM incident_help WHERE week = $1 \
             ORDER BY won DESC, player LIMIT $2",
        )
        .bind(week)
        .bind(HELPERS)
        .fetch_all(pool)
        .await
    }
}
