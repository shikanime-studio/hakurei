//! What players carry. Without a database, bags stay empty.

use std::collections::BTreeMap;

use hakurei_content::{Item, ItemKind};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;

/// Item id to how many.
pub type Items = BTreeMap<String, u32>;

#[derive(Clone, Default)]
pub struct BagStore {
    pool: Option<Pool>,
}

impl BagStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self { pool }
    }

    pub async fn load(&self, subject: &str) -> Result<Items, sqlx::Error> {
        let Some(pool) = &self.pool else {
            return Ok(Items::new());
        };
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT item_id, qty FROM inventory WHERE subject = $1 AND qty > 0")
                .bind(subject)
                .fetch_all(pool)
                .await?;
        let count = |(item, count)| (item, u32::try_from(count).unwrap_or(u32::MAX));
        Ok(rows.into_iter().map(count).collect())
    }

    /// Make one `item`. False if the bag lacks something it needs.
    pub async fn craft(&self, subject: &str, item: &Item) -> Result<bool, sqlx::Error> {
        let (Some(pool), ItemKind::Craft { needs, .. }) = (&self.pool, item.kind) else {
            return Ok(false);
        };
        let mut tx = pool.begin().await?;
        // Every bag is changed in the order of its items.
        let (before, after) = needs.split_at(needs.partition_point(|(id, _)| *id < item.id));
        for (id, count) in before {
            if !Self::take(&mut tx, subject, id, *count).await? {
                return Ok(false);
            }
        }
        Self::put(&mut tx, subject, item.id, 1).await?;
        for (id, count) in after {
            if !Self::take(&mut tx, subject, id, *count).await? {
                return Ok(false);
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Put something into a bag, inside the caller's transaction.
    pub(crate) async fn put(
        tx: &mut PgConnection,
        subject: &str,
        item: &str,
        count: u32,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO inventory (subject, item_id, qty) VALUES ($1, $2, $3) \
             ON CONFLICT (subject, item_id) DO UPDATE SET qty = inventory.qty + EXCLUDED.qty",
        )
        .bind(subject)
        .bind(item)
        .bind(i64::from(count))
        .execute(tx)
        .await?;
        Ok(())
    }

    /// Take something out of a bag, inside the caller's transaction. False if
    /// there is not enough of it.
    pub(crate) async fn take(
        tx: &mut PgConnection,
        subject: &str,
        item: &str,
        count: u32,
    ) -> Result<bool, sqlx::Error> {
        let done = sqlx::query(
            "UPDATE inventory SET qty = qty - $3 \
             WHERE subject = $1 AND item_id = $2 AND qty >= $3",
        )
        .bind(subject)
        .bind(item)
        .bind(i64::from(count))
        .execute(tx)
        .await?;
        Ok(done.rows_affected() == 1)
    }
}
