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

/// Failure modes for loading a checkpoint (issue #106).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckpointError {
    /// The storage backend itself errored (query/connection failure).
    Store(String),
    /// A checkpoint row exists but its blob cannot be deserialized — a
    /// corrupt or truncated checkpoint. Must be surfaced loudly so the server
    /// refuses to boot a silently-resurrected default world.
    Corrupt(String),
}

impl std::fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckpointError::Store(s) => write!(f, "checkpoint store error: {s}"),
            CheckpointError::Corrupt(s) => write!(f, "corrupt checkpoint: {s}"),
        }
    }
}

impl std::error::Error for CheckpointError {}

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

    /// Load the latest checkpoint.
    ///
    /// Returns `Ok(None)` when the table is empty or persistence is disabled
    /// (valid: the server should seed a fresh world). Returns `Err` when a
    /// checkpoint row exists but cannot be deserialized — a corrupt/truncated
    /// blob must fail *loudly* (issue #106), never silently fall back to a
    /// fresh world (the old `serde_json::from_value(...).ok()` swallowed the
    /// error and resurrected a default world — exactly the failure mode #106
    /// forbids).
    pub async fn load(&self) -> Result<Option<WorldSnapshot>, CheckpointError> {
        let Some(pool) = &self.pool else {
            return Ok(None);
        };
        let row: Option<(serde_json::Value,)> =
            sqlx::query_as("SELECT snapshot FROM world_checkpoint WHERE id = 0")
                .fetch_optional(pool)
                .await
                .map_err(|e| CheckpointError::Store(format!("load query failed: {e}")))?;
        let Some((value,)) = row else {
            return Ok(None);
        };
        let snap: WorldSnapshot = serde_json::from_value(value)
            .map_err(|e| CheckpointError::Corrupt(format!("checkpoint blob unparseable: {e}")))?;
        Ok(Some(snap))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// CI slice 1 of #105: with DATABASE_URL set (Postgres service container),
    /// `connect` runs migrations and the checkpoint table accepts a round-trip.
    /// Skips gracefully when unset so local dev stays frictionless (#105).
    #[tokio::test]
    async fn postgres_roundtrip_when_configured() {
        if std::env::var("DATABASE_URL")
            .map(|u| u.is_empty())
            .unwrap_or(true)
        {
            eprintln!("DATABASE_URL unset; skipping persistence test");
            return;
        }
        let p = Persistence::connect().await;
        assert!(p.is_enabled(), "DATABASE_URL set but pool disabled");

        // CI slice 2 of #106: round-trip identity. A real snapshot (with
        // entities + winner) must serialize -> store -> load byte-equivalent.
        let snap = WorldSnapshot {
            tick: 42,
            active_entity: 1,
            width: 12,
            height: 9,
            winner: Some(0),
            entity_count: 2,
            entities: vec![
                hakurei_core::world::actor::EntitySnapshot {
                    id: 0,
                    class: 0,
                    faction: 0,
                    x: 3,
                    y: 4,
                    hp: 80,
                    max_hp: 100,
                    ap: 2,
                    mp: 5,
                    alive: true,
                    statuses: vec![],
                    spellcard_set: vec![],
                    damage_dealt: 0,
                    damage_taken: 0,
                    idle_ap_turns: 0,
                },
                hakurei_core::world::actor::EntitySnapshot {
                    id: 2,
                    class: 2,
                    faction: 2,
                    x: 8,
                    y: 1,
                    hp: 0,
                    max_hp: 90,
                    ap: 0,
                    mp: 0,
                    alive: false,
                    statuses: vec![],
                    spellcard_set: vec![],
                    damage_dealt: 0,
                    damage_taken: 0,
                    idle_ap_turns: 0,
                },
            ],
        };
        p.save(&snap).await;
        let loaded = p
            .load()
            .await
            .expect("checkpoint row present")
            .expect("blob parsed");
        assert_eq!(loaded, snap, "round-trip must be byte-equivalent");

        // Empty table is a valid Ok(None), not corruption.
        // (Re-save to reset, then verify the happy path stays Ok(Some).)
        let fresh = WorldSnapshot {
            tick: 0,
            active_entity: 0,
            width: 10,
            height: 10,
            winner: None,
            entity_count: 0,
            entities: vec![],
        };
        p.save(&fresh).await;
        assert_eq!(
            p.load().await.expect("load ok"),
            Some(fresh),
            "reset snapshot round-trips"
        );
    }

    /// CI slice 2 of #106: corruption rejection. A checkpoint row whose blob
    /// is not valid WorldSnapshot JSON must be rejected with `CheckpointError::Corrupt`,
    /// never silently returned as `Ok(None)` (which would resurrect a default world).
    /// Skips when DATABASE_URL is unset (needs a real backend to inject the blob).
    #[tokio::test]
    async fn corrupt_checkpoint_rejected_loudly() {
        if std::env::var("DATABASE_URL")
            .map(|u| u.is_empty())
            .unwrap_or(true)
        {
            eprintln!("DATABASE_URL unset; skipping corruption test");
            return;
        }
        let p = Persistence::connect().await;
        assert!(p.is_enabled(), "DATABASE_URL set but pool disabled");

        // Inject a corrupt blob directly into the row (simulating a truncated
        // or partially-written checkpoint).
        {
            let pool = p.pool.as_ref().expect("pool");
            sqlx::query(
                "INSERT INTO world_checkpoint (id, snapshot, tick, updated) \
                 VALUES (0, $1, $2, now()) \
                 ON CONFLICT (id) DO UPDATE SET snapshot = EXCLUDED.snapshot, tick = EXCLUDED.tick",
            )
            .bind(serde_json::json!({"tick": "not-a-number", "width": 10}))
            .bind(0i64)
            .execute(pool)
            .await
            .expect("inject corrupt blob");
        }

        let result = p.load().await;
        match result {
            Err(CheckpointError::Corrupt(_)) => { /* expected: loud failure */ }
            other => panic!("corrupt checkpoint must be rejected, got {other:?}"),
        }
    }
}
