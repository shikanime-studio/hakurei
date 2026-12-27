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
//! The generated gRPC wire types come from the shared `hakurei-client` crate
//! (issue #96/#98): one vendored `world.proto` for the whole project, not a
//! per-crate copy. `hakurei-agent` never links `hakurei-server` or
//! `hakurei-core`.

pub mod agent;
pub mod brain;
pub mod client;
pub mod command;
pub mod gateway;
pub mod policy;
pub mod view;
pub mod vision;
pub mod vision_brain;
pub mod vision_stubs;

pub use agent::{AgentMode, AgentOutcome, run_agent};
pub use brain::{AgentPolicy, LlmClient, LlmConfig, OpenAiCompatClient};
pub use client::BattleClient;
pub use command::{Command, Coord, EntityId};
pub use policy::{DecidePolicy, RandomPolicy, ScriptedPolicy};
pub use view::{WorldView, enemies_of, simple_walk};
pub use vision_brain::VisionBrain;
