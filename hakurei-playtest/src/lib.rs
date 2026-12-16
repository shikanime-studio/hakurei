//! hakurei-playtest: the testing/critique consumer of `hakurei-agent`.
//!
//! This crate is deliberately separate from `hakurei-agent`. The agent is the
//! autonomous entity that infuses life into the world; this crate *drives one or
//! more agents* against a running server, collects trajectory telemetry, and
//! turns it into typed reports + `FIND n PASS|BUG` findings (the "advanced
//! critic"). See issue #52.

pub mod campaign;
pub mod critique;
pub mod runner;

pub use campaign::{CampaignConfig, CampaignReport, run_campaign};
pub use critique::{Finding, Severity, critique, render_findings};
pub use runner::{MatchConfig, MatchReport, TurnRecord, run_match};
