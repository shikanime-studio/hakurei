//! Postgres checkpoint store for `WorldActor` state (ADR-004).
//!
//! Snapshots the entire `WorldSnapshot` as JSONB into a single-row table.
//! The world resets on restart when no `DATABASE_URL` is set (dev mode); when
//! set, the server loads the latest snapshot on boot and checkpoints after
//! every successful `Apply`.
//!
//! `step` does not change — persistence is an actor-level concern (ADR-004).

use hakurei_core::world::actor::WorldSnapshot;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Wraps a Postgres connection pool. `None` means persistence is disabled
/// (no `DATABASE_URL`) — the server runs in-memory only (dev mode).
#[derive(Clone)]
pub struct Persistence {
    pool: Option<sqlx::PgPool>,
    // Serializes writes so tick N's save cannot land after tick N+1's
    // (issue #13: "last write wins" must preserve tick order).
    save_lock: Arc<Mutex<()>>,
}

impl Persistence {
    /// Connect to `DATABASE_URL` if set; otherwise return a disabled handle.
    /// Runs the `migrations/` directory via sqlx's migration tooling.
    pub async fn connect() -> Self {
        let url = match std::env::var("DATABASE_URL") {
            Ok(u) if !u.is_empty() => u,
            _ => {
                return Self {
                    pool: None,
                    save_lock: Arc::new(Mutex::new(())),
                };
            }
        };
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&url)
            .await
            .expect("DATABASE_URL set but connection failed");
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .expect("migrations");
        Self {
            pool: Some(pool),
            save_lock: Arc::new(Mutex::new(())),
        }
    }

    /// Load the latest checkpoint. Returns `None` if the table is empty or
    /// persistence is disabled.
    pub async fn load(&self) -> Option<WorldSnapshot> {
        let pool = self.pool.as_ref()?;
        let row: (serde_json::Value,) =
            sqlx::query_as("SELECT snapshot FROM world_checkpoint WHERE id = 0")
                .fetch_optional(pool)
                .await
                .ok()??;
        serde_json::from_value(row.0).ok()
    }

    /// Returns true if a Postgres pool is connected.
    pub fn is_enabled(&self) -> bool {
        self.pool.is_some()
    }

    /// Upsert the snapshot. Fire-and-forget errors (non-critical: the world
    /// is still authoritative in memory).
    pub async fn save(&self, snap: &WorldSnapshot) {
        let Some(pool) = &self.pool else {
            return;
        };
        // Hold the write lock so saves are applied in call order; a slow save
        // of tick N cannot overwrite tick N+1's save (issue #13).
        let _guard = self.save_lock.lock().await;
        let json = serde_json::to_value(snap).unwrap_or(serde_json::Value::Null);
        let _ = sqlx::query(
            "INSERT INTO world_checkpoint (id, snapshot, tick, updated) \
             VALUES (0, $1, $2, now()) \
             ON CONFLICT (id) DO UPDATE \
             SET snapshot = EXCLUDED.snapshot, \
                 tick = EXCLUDED.tick, \
                 updated = now()",
        )
        .bind(json)
        .bind(snap.tick as i64)
        .execute(pool)
        .await;
    }
}
