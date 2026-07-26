//! hakurei-core: domain + actors for the authoritative world simulation.
//!
//! Two top-level modules:
//!
//! - [`world`] — pure, deterministic combat sim (`step(state, command)`), the
//!   testable seam from issues #2–#5 (ADR-002).
//! - [`presence`] — Phoenix-style online tracking (ADR-003 actor tree).
//!
//! The combat `World` (#2) is authoritative state; presence is a separate
//! concern layered on top.

pub mod presence;
pub mod world;

pub use presence::{
    Broadcast, Channel, DiffResult, List, ListDiffSince, Meta, PresenceDiff, PresenceList,
    PresenceMap, PresencePayload, PresenceStatus, Session, SessionLimits, SessionStatus, Snapshot,
    Subscribe, Supervisor, Track, Tracked, Untrack, spawn_supervisor,
};
