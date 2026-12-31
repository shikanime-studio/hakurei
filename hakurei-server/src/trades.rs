//! Trades between two players, who are named by their number (`accounts`).
//!
//! Both show what they would give. Any change takes back both agreements, and a
//! player agrees to what they have seen, so nobody can swap an item at the last
//! moment. The items change bags in the transaction that ends the trade.
//!
//! Trades need a database, like the bags they are about.

use std::time::Duration;

use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;
use sqlx::types::Json;

use crate::bags::{BagStore, Items};

/// How long somebody can agree to begin a trade.
const ASKED_FOR: Duration = Duration::from_secs(60);

/// Why nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// This server keeps nothing.
    NoDatabase,
    /// The one who asks is in a trade already.
    Trading,
    /// The other one is.
    OtherTrading,
    NotAsked,
    NoTrade,
    /// The player has less than they offer, or the item does not exist.
    Missing,
    /// The offers are not what the player agreed to.
    Changed,
}

#[derive(Debug)]
pub enum TradeError {
    Refused(Refusal),
    Database(sqlx::Error),
}

impl From<Refusal> for TradeError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<sqlx::Error> for TradeError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

/// What one of the two would give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Side {
    pub player: i64,
    pub subject: String,
    pub agreed: bool,
    pub items: Items,
}

/// A trade, as one of the two sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trade {
    id: i64,
    pub revision: i64,
    pub own: Side,
    pub other: Side,
}

#[derive(Clone, Default)]
pub struct TradeStore {
    pool: Option<Pool>,
}

impl TradeStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    fn pool(&self) -> Result<&Pool, TradeError> {
        self.pool.as_ref().ok_or(Refusal::NoDatabase.into())
    }

    /// The player's trade.
    pub async fn of(&self, player: i64) -> Result<Option<Trade>, sqlx::Error> {
        match &self.pool {
            Some(pool) => read(&mut *pool.acquire().await?, player).await,
            None => Ok(None),
        }
    }

    /// Who has asked the player lately, the oldest first.
    pub async fn asking(&self, player: i64) -> Result<Vec<i64>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Vec::new());
        };
        sqlx::query_scalar(
            "SELECT host FROM trade_invite \
             WHERE guest = $1 AND sent > now() - make_interval(secs => $2) ORDER BY sent, host",
        )
        .bind(player)
        .bind(ASKED_FOR.as_secs_f64())
        .fetch_all(pool)
        .await
    }

    /// Note that `host` wants to trade with `guest`.
    pub async fn ask(&self, host: i64, guest: i64) -> Result<(), TradeError> {
        let pool = self.pool()?;
        if self.of(host).await?.is_some() {
            return Err(Refusal::Trading.into());
        }
        if self.of(guest).await?.is_some() {
            return Err(Refusal::OtherTrading.into());
        }
        sqlx::query("DELETE FROM trade_invite WHERE sent < now() - make_interval(secs => $1)")
            .bind(ASKED_FOR.as_secs_f64())
            .execute(pool)
            .await?;
        sqlx::query(
            "INSERT INTO trade_invite (host, guest) VALUES ($1, $2) \
             ON CONFLICT (guest, host) DO UPDATE SET sent = now()",
        )
        .bind(host)
        .bind(guest)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Turn somebody down. Returns whether they were still asking.
    pub async fn decline(&self, host: i64, guest: i64) -> Result<bool, TradeError> {
        let pool = self.pool()?;
        Ok(take_question(&mut *pool.acquire().await?, host, guest).await?)
    }

    /// Begin the trade that `host` asked for.
    pub async fn accept(&self, host: i64, guest: i64) -> Result<(), TradeError> {
        let mut tx = self.pool()?.begin().await?;
        if !take_question(&mut tx, host, guest).await? {
            return Err(Refusal::NotAsked.into());
        }
        let id: i64 = sqlx::query_scalar("INSERT INTO trade DEFAULT VALUES RETURNING id")
            .fetch_one(&mut *tx)
            .await?;
        // In the same order for everyone, so that two answers cannot wait for
        // each other.
        for player in [host.min(guest), host.max(guest)] {
            let done = sqlx::query(
                "INSERT INTO trade_side (player, trade) VALUES ($1, $2) \
                 ON CONFLICT (player) DO NOTHING",
            )
            .bind(player)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return Err(match player == guest {
                    true => Refusal::Trading.into(),
                    false => Refusal::OtherTrading.into(),
                });
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Replace what the player would give. Returns the other one.
    pub async fn offer(&self, player: i64, items: Items) -> Result<i64, TradeError> {
        let mut tx = self.pool()?.begin().await?;
        let trade = lock(&mut tx, player).await?;
        for (item, count) in &items {
            // Taking it back out of the bag is what ends the trade; here it is
            // enough that the player has it now.
            let enough: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM inventory \
                 WHERE subject = $1 AND item_id = $2 AND qty >= $3)",
            )
            .bind(&trade.own.subject)
            .bind(item)
            .bind(i64::from(*count))
            .fetch_one(&mut *tx)
            .await?;
            if !enough || *count == 0 {
                return Err(Refusal::Missing.into());
            }
        }
        sqlx::query("UPDATE trade SET revision = revision + 1 WHERE id = $1")
            .bind(trade.id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE trade_side SET agreed = false, \
             items = CASE WHEN player = $2 THEN $3 ELSE items END WHERE trade = $1",
        )
        .bind(trade.id)
        .bind(player)
        .bind(Json(items))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(trade.other.player)
    }

    /// Agree to the trade as it was at `revision`. When both have, the items
    /// change bags and the trade is over. Returns the other one, and whether it
    /// is over.
    pub async fn agree(&self, player: i64, revision: i64) -> Result<(i64, bool), TradeError> {
        let mut tx = self.pool()?.begin().await?;
        let trade = lock(&mut tx, player).await?;
        if trade.revision != revision {
            return Err(Refusal::Changed.into());
        }
        let other = trade.other.player;
        if !trade.other.agreed {
            sqlx::query("UPDATE trade_side SET agreed = true WHERE player = $1")
                .bind(player)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok((other, false));
        }
        swap(&mut tx, &trade).await?;
        end(&mut tx, trade.id).await?;
        tx.commit().await?;
        Ok((other, true))
    }

    /// End a trade without giving anything. Returns the other one.
    pub async fn cancel(&self, player: i64) -> Result<i64, TradeError> {
        let mut tx = self.pool()?.begin().await?;
        let trade = lock(&mut tx, player).await?;
        end(&mut tx, trade.id).await?;
        tx.commit().await?;
        Ok(trade.other.player)
    }
}

/// Bags are locked by subject and item in ascending order, here and where
/// battles pay, so that nobody waits in a circle.
async fn swap(tx: &mut PgConnection, trade: &Trade) -> Result<(), TradeError> {
    let (own, other) = (&trade.own, &trade.other);
    let mut moves = Vec::new();
    for (from, to) in [(own, other), (other, own)] {
        for (item, count) in &from.items {
            moves.push((&from.subject, item, false, *count));
            moves.push((&to.subject, item, true, *count));
        }
    }
    // Taking comes before giving, so nobody pays with what they just got.
    moves.sort();
    for (subject, item, gets, count) in moves {
        if gets {
            BagStore::put(tx, subject, item, count).await?;
        } else if !BagStore::take(tx, subject, item, count).await? {
            return Err(Refusal::Missing.into());
        }
    }
    Ok(())
}

async fn end(tx: &mut PgConnection, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM trade WHERE id = $1")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

/// The player's trade, which nobody else can change until the transaction ends.
async fn lock(tx: &mut PgConnection, player: i64) -> Result<Trade, TradeError> {
    let locked: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM trade WHERE id = (SELECT trade FROM trade_side WHERE player = $1) \
         FOR UPDATE",
    )
    .bind(player)
    .fetch_optional(&mut *tx)
    .await?;
    // While this waited, the trade may have ended and another one begun.
    let trade = read(tx, player).await?;
    let same = |trade: &Trade| Some(trade.id) == locked;
    trade.filter(same).ok_or(Refusal::NoTrade.into())
}

async fn read(db: &mut PgConnection, player: i64) -> Result<Option<Trade>, sqlx::Error> {
    type Row = (i64, i64, i64, String, bool, Json<Items>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT trade.id, revision, player, subject, agreed, items \
         FROM trade_side JOIN trade ON trade.id = trade JOIN account ON number = player \
         WHERE trade = (SELECT trade FROM trade_side WHERE player = $1) \
         ORDER BY player <> $1",
    )
    .bind(player)
    .fetch_all(db)
    .await?;
    let mut sides = Vec::new();
    let mut about = (0, 0);
    for (id, revision, player, subject, agreed, Json(items)) in rows {
        about = (id, revision);
        sides.push(Side {
            player,
            subject,
            agreed,
            items,
        });
    }
    let (Some(other), Some(own)) = (sides.pop(), sides.pop()) else {
        return Ok(None);
    };
    Ok(Some(Trade {
        id: about.0,
        revision: about.1,
        own,
        other,
    }))
}

async fn take_question(db: &mut PgConnection, host: i64, guest: i64) -> Result<bool, sqlx::Error> {
    let open: Option<bool> = sqlx::query_scalar(
        "DELETE FROM trade_invite WHERE host = $1 AND guest = $2 \
         RETURNING sent > now() - make_interval(secs => $3)",
    )
    .bind(host)
    .bind(guest)
    .bind(ASKED_FOR.as_secs_f64())
    .fetch_optional(db)
    .await?;
    Ok(open == Some(true))
}
