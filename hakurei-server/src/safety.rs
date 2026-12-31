//! Players who do not want to hear from others, and what they report about
//! them. Players are named by their number (`accounts`).

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use hakurei_gameserver::pg::Pool;

/// Most players somebody can block.
const BLOCK_LIMIT: usize = 500;
/// Most reports of one player in a day.
const REPORT_LIMIT: i64 = 10;

/// Without a pool, blocks live in memory.
#[derive(Clone, Default)]
pub struct BlockStore {
    /// Who blocks, and whom.
    mem: Arc<Mutex<BTreeSet<(i64, i64)>>>,
    pool: Option<Pool>,
}

impl BlockStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// Whom the player blocks, the latest first.
    pub async fn blocked_by(&self, player: i64) -> Result<Vec<i64>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let theirs = mem.iter().filter(|(who, _)| *who == player);
            return Ok(theirs.map(|(_, blocked)| *blocked).collect());
        };
        sqlx::query_scalar("SELECT blocked FROM block WHERE player = $1 ORDER BY since DESC")
            .bind(player)
            .fetch_all(pool)
            .await
    }

    /// Who among `others` blocks the player.
    pub async fn blockers_of(
        &self,
        player: i64,
        others: &[i64],
    ) -> Result<BTreeSet<i64>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let blocks = others
                .iter()
                .filter(|other| mem.contains(&(**other, player)));
            return Ok(blocks.copied().collect());
        };
        let blockers: Vec<i64> =
            sqlx::query_scalar("SELECT player FROM block WHERE blocked = $1 AND player = ANY($2)")
                .bind(player)
                .bind(others)
                .fetch_all(pool)
                .await?;
        Ok(blockers.into_iter().collect())
    }

    /// False if the player blocks too many already.
    pub async fn block(&self, player: i64, other: i64) -> Result<bool, sqlx::Error> {
        if self.blocked_by(player).await?.len() >= BLOCK_LIMIT {
            return Ok(false);
        }
        match &self.pool {
            Some(pool) => {
                sqlx::query(
                    "INSERT INTO block (player, blocked) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                )
                .bind(player)
                .bind(other)
                .execute(pool)
                .await?;
            }
            None => {
                self.mem.lock().unwrap().insert((player, other));
            }
        }
        Ok(true)
    }

    pub async fn unblock(&self, player: i64, other: i64) -> Result<(), sqlx::Error> {
        match &self.pool {
            Some(pool) => {
                sqlx::query("DELETE FROM block WHERE player = $1 AND blocked = $2")
                    .bind(player)
                    .bind(other)
                    .execute(pool)
                    .await?;
            }
            None => {
                self.mem.lock().unwrap().remove(&(player, other));
            }
        }
        Ok(())
    }
}

/// What somebody says about another player.
#[derive(Debug, Clone)]
pub struct Report {
    pub reporter: i64,
    pub reported: i64,
    /// What the reported player is called now.
    pub name: String,
    pub reason: &'static str,
    pub note: String,
    /// What the reporter says they heard.
    pub heard: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Filed {
    Yes,
    /// The reporter has sent too many today.
    TooMany,
    /// This server keeps nothing.
    NoDatabase,
}

#[derive(Clone, Default)]
pub struct ReportStore {
    pool: Option<Pool>,
}

impl ReportStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    pub async fn file(&self, report: Report) -> Result<Filed, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Filed::NoDatabase);
        };
        let done = sqlx::query(
            "INSERT INTO report (reporter, reported, name, reason, note, heard) \
             SELECT $1, $2, $3, $4, $5, $6 \
             WHERE (SELECT count(*) FROM report \
                    WHERE reporter = $1 AND created > now() - interval '1 day') < $7",
        )
        .bind(report.reporter)
        .bind(report.reported)
        .bind(report.name)
        .bind(report.reason)
        .bind(report.note)
        .bind(report.heard)
        .bind(REPORT_LIMIT)
        .execute(pool)
        .await?;
        Ok(match done.rows_affected() {
            0 => Filed::TooMany,
            _ => Filed::Yes,
        })
    }
}
