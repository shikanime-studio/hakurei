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

/// Single-row checkpoint table for the authoritative world state.
const SCHEMA: &str = "\
CREATE TABLE IF NOT EXISTS world_checkpoint (\
    id       SMALLINT PRIMARY KEY DEFAULT 0,\
    snapshot JSONB   NOT NULL,\
    tick     BIGINT  NOT NULL,\
    updated  TIMESTAMPTZ NOT NULL DEFAULT now()\
)";

/// Wraps a Postgres connection pool. `None` means persistence is disabled
/// (no `DATABASE_URL`) — the server runs in-memory only (dev mode).
#[derive(Clone)]
pub struct Persistence {
    pool: Option<sqlx::PgPool>,
}

impl Persistence {
    /// Connect to `DATABASE_URL` if set; otherwise return a disabled handle.
    pub async fn connect() -> Self {
        let url = match std::env::var("DATABASE_URL") {
            Ok(u) if !u.is_empty() => u,
            _ => return Self { pool: None },
        };
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&url)
            .await
            .expect("DATABASE_URL set but connection failed");
        sqlx::query(SCHEMA).execute(&pool).await.expect("schema");
        Self { pool: Some(pool) }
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
