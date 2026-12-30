//! What players sell on the market (docs/design/gdd.md, "Economy and social
//! life"). Sellers are named by their number (`accounts`), and buyers do not
//! learn who they are.
//!
//! A lot is several of one item for one price, and somebody buys all of it. Its
//! items are out of the seller's bag from the start, so nobody sells the same
//! thing twice. Without a database there is no market, like there are no bags.

use hakurei_content::{ITEMS, ItemKind, MARKET_DAYS, OFFERING, market_fee};
use hakurei_gameserver::pg::Pool;

use crate::bags::BagStore;

/// How many lots of one player can wait for a buyer.
const LOT_LIMIT: i64 = 10;

/// How many lots of each item the players see, the cheapest first.
const SHOWN: i64 = 20;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Lot {
    pub id: i64,
    pub item_id: String,
    pub count: i64,
    /// For all of them, in offerings.
    pub price: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct OwnLot {
    #[sqlx(flatten)]
    pub lot: Lot,
    pub sold: bool,
    /// It waited too long. Nobody else sees it, and the seller can take it back.
    pub expired: bool,
}

/// Why nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NoDatabase,
    /// The seller has as many lots as they can.
    TooMany,
    /// The seller lacks the items.
    NoItems,
    /// The buyer lacks the offerings.
    NoMoney,
    /// The lot is sold, too old, taken back, or not theirs to touch.
    Gone,
}

#[derive(Debug)]
pub enum MarketError {
    Refused(Refusal),
    Database(sqlx::Error),
}

impl From<Refusal> for MarketError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<sqlx::Error> for MarketError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

/// What the seller hears about a sale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sale {
    pub seller: i64,
    pub lot: Lot,
}

#[derive(Clone, Default)]
pub struct MarketStore {
    pool: Option<Pool>,
}

impl MarketStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    fn pool(&self) -> Result<&Pool, MarketError> {
        self.pool.as_ref().ok_or(Refusal::NoDatabase.into())
    }

    /// The cheapest lots of every item that `player` could buy.
    pub async fn open(&self, player: i64) -> Result<Vec<Lot>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Vec::new());
        };
        let items = ITEMS.iter().filter(|item| item.kind != ItemKind::Money);
        let items: Vec<_> = items.map(|item| item.id).collect();
        sqlx::query_as(
            "SELECT cheapest.* FROM unnest($1::text[]) AS wanted CROSS JOIN LATERAL ( \
                 SELECT id, item_id, count, price FROM lot \
                 WHERE item_id = wanted AND sold IS NULL AND seller <> $2 \
                 AND listed > now() - make_interval(days => $3) \
                 ORDER BY price::float8 / count, id LIMIT $4) AS cheapest",
        )
        .bind(items)
        .bind(player)
        .bind(MARKET_DAYS)
        .bind(SHOWN)
        .fetch_all(pool)
        .await
    }

    /// The player's own lots, the newest first.
    pub async fn own(&self, player: i64) -> Result<Vec<OwnLot>, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Vec::new());
        };
        sqlx::query_as(
            "SELECT id, item_id, count, price, sold IS NOT NULL AS sold, \
             sold IS NULL AND listed <= now() - make_interval(days => $2) AS expired \
             FROM lot WHERE seller = $1 \
             AND (sold IS NULL OR sold > now() - make_interval(days => $2)) ORDER BY id DESC",
        )
        .bind(player)
        .bind(MARKET_DAYS)
        .fetch_all(pool)
        .await
    }

    /// Move items from the seller's bag into a new lot.
    pub async fn sell(
        &self,
        seller: i64,
        item: &str,
        count: u32,
        price: u32,
    ) -> Result<(), MarketError> {
        let mut tx = self.pool()?.begin().await?;
        // One new lot of a seller at a time, so that the count below holds.
        let subject: String =
            sqlx::query_scalar("SELECT subject FROM account WHERE number = $1 FOR NO KEY UPDATE")
                .bind(seller)
                .fetch_one(&mut *tx)
                .await?;
        sqlx::query(
            "DELETE FROM lot WHERE seller = $1 AND sold < now() - make_interval(days => $2)",
        )
        .bind(seller)
        .bind(MARKET_DAYS)
        .execute(&mut *tx)
        .await?;
        let waiting: i64 =
            sqlx::query_scalar("SELECT count(*) FROM lot WHERE seller = $1 AND sold IS NULL")
                .bind(seller)
                .fetch_one(&mut *tx)
                .await?;
        if waiting >= LOT_LIMIT {
            return Err(Refusal::TooMany.into());
        }
        if !BagStore::take(&mut tx, &subject, item, count).await? {
            return Err(Refusal::NoItems.into());
        }
        sqlx::query("INSERT INTO lot (seller, item_id, count, price) VALUES ($1, $2, $3, $4)")
            .bind(seller)
            .bind(item)
            .bind(i64::from(count))
            .bind(i64::from(price))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Pay for a lot and get its items. The seller gets the price without the
    /// fee, which nobody gets.
    pub async fn buy(&self, buyer: i64, id: i64) -> Result<Sale, MarketError> {
        let mut tx = self.pool()?.begin().await?;
        // Of two buyers, the second waits here and then finds it sold.
        type Row = (i64, String, i64, i64);
        let row: Option<Row> = sqlx::query_as(
            "UPDATE lot SET sold = now() WHERE id = $1 AND seller <> $2 AND sold IS NULL \
             AND listed > now() - make_interval(days => $3) \
             RETURNING seller, item_id, count, price",
        )
        .bind(id)
        .bind(buyer)
        .bind(MARKET_DAYS)
        .fetch_optional(&mut *tx)
        .await?;
        let (seller, item_id, count, price) = row.ok_or(Refusal::Gone)?;
        let subjects = "SELECT subject FROM account WHERE number = $1";
        let pays: String = sqlx::query_scalar(subjects)
            .bind(buyer)
            .fetch_one(&mut *tx)
            .await?;
        let earns: String = sqlx::query_scalar(subjects)
            .bind(seller)
            .fetch_one(&mut *tx)
            .await?;
        let whole = |n: i64| u32::try_from(n).map_err(|e| sqlx::Error::Decode(e.into()));
        let cost = whole(price)?;
        let earned = cost.saturating_sub(market_fee(cost));
        // Bags are changed by subject and item in ascending order, everywhere.
        let mut moves = [
            (&pays, OFFERING, false, cost),
            (&pays, item_id.as_str(), true, whole(count)?),
            (&earns, OFFERING, true, earned),
        ];
        moves.sort();
        for (subject, item, gets, count) in moves {
            if gets {
                BagStore::put(&mut tx, subject, item, count).await?;
            } else if !BagStore::take(&mut tx, subject, item, count).await? {
                return Err(Refusal::NoMoney.into());
            }
        }
        tx.commit().await?;
        let lot = Lot {
            id,
            item_id,
            count,
            price,
        };
        Ok(Sale { seller, lot })
    }

    /// Put what nobody has bought back into the seller's bag.
    pub async fn take_back(&self, seller: i64, id: i64) -> Result<(), MarketError> {
        let mut tx = self.pool()?.begin().await?;
        let lot: Option<(String, String, i64)> = sqlx::query_as(
            "DELETE FROM lot USING account \
             WHERE id = $1 AND seller = $2 AND number = seller AND sold IS NULL \
             RETURNING subject, item_id, count",
        )
        .bind(id)
        .bind(seller)
        .fetch_optional(&mut *tx)
        .await?;
        let (subject, item, count) = lot.ok_or(Refusal::Gone)?;
        let count = u32::try_from(count).map_err(|e| sqlx::Error::Decode(e.into()))?;
        BagStore::put(&mut tx, &subject, &item, count).await?;
        tx.commit().await?;
        Ok(())
    }
}
