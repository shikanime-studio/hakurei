//! Phoenix `Presence` data model + actors (ADR-003).
//!
//! The data model lives here; the actors are split into [`presence`] (one
//! Phoenix-Presence instance), [`channel`] (a classic MMORPG channel wrapping a
//! `Presence`), and [`supervisor`] (the root owning the whole tree). Presence is
//! `topic => %{key => %{metas: [...]}}`, where each `key` holds a set of `Meta`
//! entries keyed by a unique `presence_ref`.

use std::collections::HashMap;

use kameo::Reply;

pub mod channel;
pub mod presence;
pub mod supervisor;

pub use channel::{BroadcastDelta, Channel, Snapshot};
pub use presence::Presence;
pub use presence::{
    DiffResult, List, ListDiffSince, PresenceList, Session, SessionLimits, SessionStatus,
    Subscribe, Track, Tracked, Untrack,
};
pub use supervisor::{Supervisor, spawn_supervisor};

/// A presence-change broadcast delivered to every subscriber (Phoenix
/// Channels style: a lean delta + revision). Published through
/// `kameo_actors::pubsub::Publish`; subscribers implement `Message<Broadcast>`.
#[derive(Debug, Clone, Reply)]
pub struct Broadcast {
    pub diff: PresenceDiff,
    pub rev: u64,
}

/// Client presence payload (Phoenix lets the caller put anything here, but we
/// pin a `tick` (world revision the payload was stamped at) and a `status` so
/// subscribers get liveness + ordering for free). The original free-form
/// client data lives in `data`.
#[derive(Debug, Clone, PartialEq, Eq, Reply)]
pub struct PresencePayload {
    /// World revision at which this payload was last stamped.
    pub tick: u64,
    /// Liveness status of the client.
    pub status: PresenceStatus,
    /// Opaque client data (the original free-form payload).
    pub data: String,
}

impl From<String> for PresencePayload {
    fn from(value: String) -> Self {
        PresencePayload {
            tick: 0,
            status: PresenceStatus::Online,
            data: value,
        }
    }
}

impl PresencePayload {
    pub fn as_data(&self) -> &str {
        &self.data
    }
}

/// One client's presence metadata (Phoenix `meta`).
#[derive(Debug, Clone, Reply)]
pub struct Meta {
    /// Unique per join (Phoenix `presence_ref`).
    pub presence_ref: String,
    /// Client payload (carries the liveness `status` + `tick`).
    pub payload: PresencePayload,
}

/// Presence-level status of a meta entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Reply)]
pub enum PresenceStatus {
    Online,
    Idle,
}

/// Phoenix `Presence` for one key: a map of `presence_ref -> Meta`.
#[derive(Debug, Clone, Default, Reply)]
pub struct PresenceMap {
    pub metas: HashMap<String, Meta>,
}

/// Phoenix `Presence.diff/2` result: only the *changed* metas per key.
#[derive(Debug, Clone, Default, Reply)]
pub struct PresenceDiff {
    pub joins: HashMap<String, PresenceMap>,
    pub leaves: HashMap<String, PresenceMap>,
}

impl PresenceMap {
    /// Phoenix `Presence.diff(current, previous)`: metas present in `current`
    /// but not `previous` are joins; absent ones are leaves.
    pub fn diff(
        current: &HashMap<String, PresenceMap>,
        previous: &HashMap<String, PresenceMap>,
    ) -> PresenceDiff {
        let mut joins = HashMap::new();
        let mut leaves = HashMap::new();
        for (key, prev) in previous {
            match current.get(key) {
                None => {
                    leaves.insert(key.clone(), prev.clone());
                }
                Some(cur) => {
                    let removed: HashMap<_, _> = prev
                        .metas
                        .iter()
                        .filter(|(r, _)| !cur.metas.contains_key(*r))
                        .map(|(r, m)| (r.clone(), m.clone()))
                        .collect();
                    if !removed.is_empty() {
                        leaves.insert(key.clone(), PresenceMap { metas: removed });
                    }
                }
            }
        }
        for (key, cur) in current {
            match previous.get(key) {
                None => {
                    joins.insert(key.clone(), cur.clone());
                }
                Some(prev) => {
                    let added: HashMap<_, _> = cur
                        .metas
                        .iter()
                        .filter(|(r, _)| !prev.metas.contains_key(*r))
                        .map(|(r, m)| (r.clone(), m.clone()))
                        .collect();
                    if !added.is_empty() {
                        joins.insert(key.clone(), PresenceMap { metas: added });
                    }
                }
            }
        }
        PresenceDiff { joins, leaves }
    }
}

static PRESENCE_REF: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Monotonic, process-unique presence reference (Phoenix `presence_ref`).
pub fn new_presence_ref() -> String {
    format!(
        "phx-{:x}",
        PRESENCE_REF.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}
