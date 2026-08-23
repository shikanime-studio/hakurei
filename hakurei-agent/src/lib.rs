//! hakurei-agent: AI-agent-driven advanced critic & playtest for hakurei.
//!
//! `hakurei-agent` is a *client* of `hakurei-server` (the gateway). It speaks
//! the existing gRPC `BattleService` — exactly like the `critic.rs` /
//! `playtest.rs` live harnesses (PR #46) — but the "brain" is a pluggable
//! [`DecidePolicy`] (scripted, random, or LLM-backed) instead of the static
//! in-process `ai::decide`. A [`match_runner`] orchestrates many agent
//! instances as players and turns trajectory telemetry into [`critique`] findings.
//!
//! See `hakurei/.hermes/plans/2026-08-23_145000-hakurei-agent-plan.md`.

pub mod agent;
pub mod campaign;
pub mod client;
pub mod critique;
pub mod policy;
pub mod runner;
pub mod view;

pub use agent::{AgentOutcome, run_agent};
pub use campaign::{CampaignConfig, CampaignReport, run_campaign};
pub use client::BattleClient;
pub use critique::{Finding, critique};
pub use policy::{DecidePolicy, RandomPolicy, ScriptedPolicy};
pub use runner::MatchReport;
pub use view::WorldView;
