//! hakurei-agent: the autonomous entity that infuses life into the world.
//!
//! `hakurei-agent` is NOT a testing framework. It is an autonomous entity —
//! a player or NPC that connects to `hakurei-server` over gRPC and acts like a
//! real one, driving the world forward. The body (gRPC client) and the brain
//! ([`DecidePolicy`]) are the core; the brain is swappable. A persistent
//! [`run_agent`] loop is the "always-on" behavior that keeps entities alive.
//!
//! Testing/critique is a *separate* concern, owned by the `hakurei-playtest`
//! crate which depends on `hakurei-agent` and observes/drives it. See issue
//! #52 and the plan in `.hermes/plans/2026-08-23_180000-hakurei-agent-entity-driver.md`.
//!
//! This crate depends only on `tonic`/`prost` and the vendored `world.proto`
//! (compiled in `build.rs`). It never links `hakurei-server` or `hakurei-core`.

// Generated from the vendored proto (build.rs). Re-exported so callers can name
// the wire types without reaching into the generated module.
pub mod world {
    tonic::include_proto!("world");
}

pub mod agent;
pub mod brain;
pub mod client;
pub mod command;
pub mod policy;
pub mod view;

pub use agent::{AgentMode, AgentOutcome, run_agent};
pub use brain::{AgentPolicy, LlmClient, LlmConfig, OpenAiCompatClient};
pub use client::BattleClient;
pub use command::{Command, Coord, EntityId};
pub use policy::{DecidePolicy, RandomPolicy, ScriptedPolicy};
pub use view::{WorldView, enemies_of, simple_walk};
