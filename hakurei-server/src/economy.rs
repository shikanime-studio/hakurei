//! Economy (#185 slice 1): inventory and professions/recipes.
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

use hakurei_gameserver::pg::Pool;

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
    pool: Option<Pool>,
}

impl InventoryStore {
    /// Items in Postgres, or in memory when there is no pool.
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            craft_lock: Arc::default(),
            pool,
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn craft_consumes_inputs_and_produces_output() {
        let inv = InventoryStore::new(None);
        inv.add("crafter-1", "yinlignium", 10).await;
        inv.add("crafter-1", "youkaifiber", 10).await;
        let recipe = &recipe_book()[0];

        inv.craft("crafter-1", recipe, 1).await.expect("craft ok");
        assert_eq!(inv.qty("crafter-1", "hakurei_charm").await, 1);
        assert_eq!(inv.qty("crafter-1", "yinlignium").await, 7);
        assert_eq!(inv.qty("crafter-1", "youkaifiber").await, 8);

        // Insufficient inputs: all-or-nothing, no partial consumption.
        let broke = InventoryStore::new(None);
        broke.add("crafter-2", "yinlignium", 3).await; // missing fiber
        assert!(broke.craft("crafter-2", recipe, 1).await.is_err());
        assert_eq!(broke.qty("crafter-2", "yinlignium").await, 3, "no dupe");
    }
}
