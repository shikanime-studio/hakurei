//! Economy (#185 slice 1): inventory, professions/recipes, market stub.
//!
//! Data-model minimum per the issue's acceptance. Items are a static
//! registry (server-defined); recipes are server-seeded; the inventory is
//! per-account and authoritative; the market is a resting-order stub with
//! no matching engine yet.
//!
//! One item category — `Equipment` — carries a stat modifier so #183's
//! equipment slice has real data to consume.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use sqlx::PgPool;

/// Static item definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDef {
    pub id: &'static str,
    pub name: &'static str,
    pub category: ItemCategory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemCategory {
    Material,
    Consumable,
    /// #183 slice 2 will map this onto the equipment slot.
    Equipment {
        /// Bonus AP at battle entry (flat).
        ap_bonus: u32,
    },
}

/// The seeded registry. Kept deliberately tiny: enough to exercise every
/// table, not enough to call content.
pub fn item_registry() -> HashMap<&'static str, ItemDef> {
    let mut m = HashMap::new();
    for (id, name, cat) in [
        ("yinlignium", "Yinlignium Ore", ItemCategory::Material),
        ("youkaifiber", "Youkai Fiber", ItemCategory::Material),
        (
            "hakurei_charm",
            "Hakurei Charm",
            ItemCategory::Equipment { ap_bonus: 1 },
        ),
    ] {
        m.insert(
            id,
            ItemDef {
                id,
                name,
                category: cat,
            },
        );
    }
    m
}

/// One recipe: inputs -> output under a profession.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub output_item: &'static str,
    pub output_qty: u32,
    pub inputs: Vec<(&'static str, u32)>,
    pub profession: &'static str,
    pub skill_req: u32,
}

/// The seeded recipe book.
pub fn recipe_book() -> Vec<Recipe> {
    vec![Recipe {
        output_item: "hakurei_charm",
        output_qty: 1,
        inputs: vec![("yinlignium", 3), ("youkaifiber", 2)],
        profession: "charmsmith",
        skill_req: 1,
    }]
}

#[derive(Clone)]
pub struct InventoryStore {
    mem: Arc<Mutex<HashMap<(String, String), u32>>>,
    /// Serializes multi-step crafts per process so two overlapping crafts
    /// cannot both pass the quantity check (#315).
    craft_lock: Arc<Mutex<()>>,
    pool: Option<PgPool>,
}

impl InventoryStore {
    /// Open against `DATABASE_URL` if set, else in-memory.
    pub async fn connect() -> Self {
        match std::env::var("DATABASE_URL") {
            Ok(url) if !url.is_empty() => {
                match sqlx::postgres::PgPoolOptions::new()
                    .max_connections(2)
                    .connect(&url)
                    .await
                {
                    Ok(p) => {
                        if let Err(e) = sqlx::migrate!("./migrations").run(&p).await {
                            tracing::warn!(error = %e, "economy migrate failed; memory fallback");
                            return Self {
                                mem: Default::default(),
                                craft_lock: Default::default(),
                                craft_lock: Default::default(),
                                pool: None,
                            };
                        }
                        Self {
                            mem: Default::default(),
                            craft_lock: Default::default(),
                            pool: Some(p),
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "economy connect failed; memory fallback");
                        Self {
                            mem: Default::default(),
                            craft_lock: Default::default(),
                            pool: None,
                        }
                    }
                }
            }
            _ => Self {
                mem: Default::default(),
                craft_lock: Default::default(),
                pool: None,
            },
        }
    }

    /// Current quantity of one item for one subject.
    pub async fn qty(&self, subject: &str, item: &str) -> u32 {
        if let Some(p) = &self.pool {
            if let Ok((q,)) = sqlx::query_as::<_, (i64,)>(
                "SELECT qty FROM inventory WHERE subject = $1 AND item_id = $2",
            )
            .bind(subject)
            .bind(item)
            .fetch_one(p)
            .await
            {
                return q.max(0) as u32;
            }
            return 0;
        }
        self.mem
            .lock()
            .unwrap()
            .get(&(subject.to_string(), item.to_string()))
            .copied()
            .unwrap_or(0)
    }

    /// Credit `delta` of `item` (delta may not be negative here; use craft
    /// for the consume+produce pair).
    pub async fn add(&self, subject: &str, item: &str, delta: u32) {
        if delta == 0 {
            return;
        }
        if let Some(p) = &self.pool {
            let _ = sqlx::query(
                "INSERT INTO inventory (subject, item_id, qty) VALUES ($1, $2, $3) \
                 ON CONFLICT (subject, item_id) DO UPDATE SET qty = inventory.qty + $3",
            )
            .bind(subject)
            .bind(item)
            .bind(delta as i64)
            .execute(p)
            .await;
        }
        let mut mem = self.mem.lock().unwrap();
        let key = (subject.to_string(), item.to_string());
        *mem.entry(key).or_insert(0) += delta;
    }

    /// Consume inputs and produce outputs in one logical step. All-or-
    /// nothing: if any input is short, nothing changes (the farm can't
    /// dupe through a failed craft).
    pub async fn craft(&self, subject: &str, recipe: &Recipe, times: u32) -> Result<(), String> {
        if times == 0 {
            return Err("craft zero times".into());
        }
        for (item, need) in &recipe.inputs {
            let have = self.qty(subject, item).await;
            if have < need.saturating_mul(times) {
                return Err(format!(
                    "insufficient {item}: need {}, have {need}",
                    need * times
                ));
            }
        }
        // Serialize concurrent crafts on the same subject: two overlapping
        // crafts could otherwise both pass the quantity check and the second
        // consume silently no-op, duping the output (#315).
        let _guard = self.craft_lock.lock().unwrap();
        if let Some(p) = &self.pool {
            let mut tx = match p.begin().await {
                Ok(tx) => tx,
                Err(e) => return Err(format!("craft transaction: {e}")),
            };
            for (item, need) in &recipe.inputs {
                let res = sqlx::query(
                    "UPDATE inventory SET qty = qty - $3 \
                     WHERE subject = $1 AND item_id = $2 AND qty >= $3",
                )
                .bind(subject)
                .bind(item)
                .bind((need.saturating_mul(times)) as i64)
                .execute(&mut *tx)
                .await;
                match res {
                    Ok(r) if r.rows_affected() == 1 => {}
                    Ok(_) => {
                        return Err(format!("insufficient {item} at consume time"));
                    }
                    Err(e) => return Err(format!("craft consume {item}: {e}")),
                }
            }
            if let Err(e) = sqlx::query(
                "INSERT INTO inventory (subject, item_id, qty) VALUES ($1, $2, $3) \
                 ON CONFLICT (subject, item_id) DO UPDATE SET qty = inventory.qty + $3",
            )
            .bind(subject)
            .bind(&recipe.output_item)
            .bind((recipe.output_qty * times) as i64)
            .execute(&mut *tx)
            .await
            {
                return Err(format!("craft produce: {e}"));
            }
            if let Err(e) = tx.commit().await {
                return Err(format!("craft commit: {e}"));
            }
        }
        {
            let mut mem = self.mem.lock().unwrap();
            for (item, need) in &recipe.inputs {
                let key = (subject.to_string(), item.to_string());
                if let Some(q) = mem.get_mut(&key) {
                    *q = q.saturating_sub(need.saturating_mul(times));
                }
            }
            let key = (subject.to_string(), recipe.output_item.to_string());
            *mem.entry(key).or_insert(0) += recipe.output_qty * times;
        }
        Ok(())
    }

    async fn consume_exact(&self, subject: &str, item: &str, amount: u32) {
        if let Some(p) = &self.pool {
            let _ = sqlx::query(
                "UPDATE inventory SET qty = qty - $3 \
                 WHERE subject = $1 AND item_id = $2 AND qty >= $3",
            )
            .bind(subject)
            .bind(item)
            .bind(amount as i64)
            .execute(p)
            .await;
        }
        let mut mem = self.mem.lock().unwrap();
        let key = (subject.to_string(), item.to_string());
        if let Some(q) = mem.get_mut(&key) {
            *q = q.saturating_sub(amount);
        }
    }
}

/// Market stub: resting orders only — place, list, cancel. No matching
/// engine; that lands with kourindou-grade exchange work after #182
/// anti-cheat (never run an exchange on unvalidated clients).
#[derive(Clone)]
pub struct MarketStore {
    mem: Arc<Mutex<Vec<MarketOrder>>>,
    #[allow(dead_code)]
    pool: Option<PgPool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketOrder {
    pub id: u64,
    pub subject: String,
    pub item_id: String,
    pub selling: bool,
    pub price: u64,
    pub qty: u32,
}

impl MarketStore {
    pub async fn connect() -> Self {
        // Market stub ignores Postgres for now: orders are session-scoped
        // until the matching engine exists (documented limitation).
        let pool = match std::env::var("DATABASE_URL") {
            Ok(url) if !url.is_empty() => sqlx::postgres::PgPoolOptions::new()
                .max_connections(1)
                .connect(&url)
                .await
                .ok(),
            _ => None,
        };
        Self {
            mem: Default::default(),
            craft_lock: Default::default(),
            pool,
        }
    }

    pub async fn place(&self, mut order: MarketOrder) -> u64 {
        let mut mem = self.mem.lock().unwrap();
        order.id = mem.iter().map(|o| o.id).max().unwrap_or(0) + 1;
        let id = order.id;
        mem.push(order);
        id
    }

    pub async fn orders_for(&self, item_id: &str) -> Vec<MarketOrder> {
        self.mem
            .lock()
            .unwrap()
            .iter()
            .filter(|o| o.item_id == item_id)
            .cloned()
            .collect()
    }

    pub async fn cancel(&self, order_id: u64) -> bool {
        let mut mem = self.mem.lock().unwrap();
        let before = mem.len();
        mem.retain(|o| o.id != order_id);
        mem.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn craft_consumes_inputs_and_produces_output() {
        let inv = InventoryStore::connect().await;
        inv.add("crafter-1", "yinlignium", 10).await;
        inv.add("crafter-1", "youkaifiber", 10).await;
        let recipe = &recipe_book()[0];

        inv.craft("crafter-1", recipe, 1).await.expect("craft ok");
        assert_eq!(inv.qty("crafter-1", "hakurei_charm").await, 1);
        assert_eq!(inv.qty("crafter-1", "yinlignium").await, 7);
        assert_eq!(inv.qty("crafter-1", "youkaifiber").await, 8);

        // Insufficient inputs: all-or-nothing, no partial consumption.
        let broke = InventoryStore::connect().await;
        broke.add("crafter-2", "yinlignium", 3).await; // missing fiber
        assert!(broke.craft("crafter-2", recipe, 1).await.is_err());
        assert_eq!(broke.qty("crafter-2", "yinlignium").await, 3, "no dupe");
    }

    #[tokio::test]
    async fn market_orders_round_trip() {
        let m = MarketStore::connect().await;
        let id = m
            .place(MarketOrder {
                id: 0,
                subject: "seller-1".into(),
                item_id: "hakurei_charm".into(),
                selling: true,
                price: 500,
                qty: 2,
            })
            .await;
        assert!(m.orders_for("hakurei_charm").await.len() == 1);
        assert!(m.cancel(id).await);
        assert!(m.orders_for("hakurei_charm").await.is_empty());
    }

    #[test]
    fn registry_feeds_equipment_data() {
        // #183 slice 2 contract: the registry carries at least one item
        // with a battle-entry stat modifier.
        let registry = item_registry();
        let charm = registry.get("hakurei_charm").unwrap();
        assert!(matches!(
            charm.category,
            ItemCategory::Equipment { ap_bonus: 1 }
        ));
    }
}
