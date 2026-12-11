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

pub use campaign::{run_campaign, CampaignConfig, CampaignReport};
pub use critique::{critique, render_findings, Finding, Severity};
pub use runner::{run_match, MatchConfig, MatchReport, TurnRecord};
