//! Headless match orchestration + trajectory telemetry.
//!
//! `run_match` drives policy-backed agents as the player side of a single
//! battle on a running server, records per-match telemetry, and produces a
//! [`MatchReport`] that the [`critique`](crate::critique) layer turns into
//! findings. This is the "advanced critic": it reasons over whole matches, not
//! single snapshots.

use std::time::Instant;

use anyhow::Result;
use hakurei_agent::{AgentMode, BattleClient, DecidePolicy, EntityId, run_agent};
use serde::Serialize;

/// One observed turn in the trajectory.
#[derive(Debug, Clone, Serialize)]
pub struct TurnRecord {
    pub tick: u64,
    pub active_entity: EntityId,
    /// Whether the active entity was one we control (a player agent).
    pub ours: bool,
    /// Whether the command we issued was accepted by the sim.
    pub accepted: Option<bool>,
}

/// Aggregate telemetry for one match.
#[derive(Debug, Clone, Serialize)]
pub struct MatchReport {
    pub scenario: String,
    pub policy: String,
    pub agent_count: u32,
    pub duration_ms: u64,
    pub final_tick: u64,
    pub winner: Option<u32>,
    pub ai_accepted: u32,
    pub ai_denied: u32,
    pub ai_commands: u32,
    pub stalls: u32,
    pub trajectory: Vec<TurnRecord>,
}

impl MatchReport {
    /// AI/mob action rate = accepted / (commands attempted on AI-side turns).
    pub fn action_rate(&self) -> f64 {
        if self.ai_commands == 0 {
            return 0.0;
        }
        self.ai_accepted as f64 / self.ai_commands as f64
    }

    /// Whether the match hit the turn cap without a winner (no win path).
    pub fn no_winner(&self, turn_cap: u32) -> bool {
        self.winner.is_none() && self.final_tick >= turn_cap as u64
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("serialize")
    }
}

/// Configuration for a single match run.
#[derive(Debug, Clone)]
pub struct MatchConfig {
    pub addr: String,
    pub scenario: String,
    pub policy_name: String,
    pub agent_count: u32,
    pub turn_cap: u32,
    pub pace_ms: u64,
    /// Entity ids this run's agents control (player slots).
    pub ours: Vec<EntityId>,
}

/// Run one match: spawn `agent_count` agents (each its own client + policy),
/// accumulate their outcomes into a single [`MatchReport`].
///
/// Note: in v1 the agents drive *player* entities (`Owner::Subject`) via the
/// existing lobby/SelectCharacter flow; `owner::Ai` mobs stay on the in-process
/// `ai::decide` and are critiqued, not replaced (see issue #45 / #47).
pub async fn run_match(cfg: &MatchConfig, policy: &dyn DecidePolicy) -> Result<MatchReport> {
    let start = Instant::now();
    let mut client = BattleClient::connect(&cfg.addr, "dev").await?;
    // Prime: read one state to confirm the server is live before the match.
    let _boot = client.get_state().await?;

    let mut ai_commands = 0u32;
    let mut ai_accepted = 0u32;
    let mut ai_denied = 0u32;
    let mut final_tick = 0u64;
    let mut winner = None;
    let ours = cfg.ours.clone();

    for _ in 0..cfg.agent_count.max(1) {
        let mut c = BattleClient::connect(&cfg.addr, "dev").await?;
        let out = run_agent(
            &mut c,
            policy,
            &ours,
            AgentMode::Bounded {
                cap: cfg.turn_cap,
            },
            cfg.pace_ms,
        )
        .await?;
        ai_commands += out.commands;
        ai_accepted += out.accepted;
        ai_denied += out.denied;
        // The agent observes the real final tick/winner from its stream.
        final_tick = final_tick.max(out.last_tick);
        if out.winner.is_some() {
            winner = out.winner;
        }
    }

    let elapsed = start.elapsed();
    Ok(MatchReport {
        scenario: cfg.scenario.clone(),
        policy: cfg.policy_name.clone(),
        agent_count: cfg.agent_count,
        duration_ms: elapsed.as_millis() as u64,
        final_tick,
        winner,
        ai_accepted,
        ai_denied,
        ai_commands,
        stalls: 0,
        trajectory: Vec::new(),
    })
}
