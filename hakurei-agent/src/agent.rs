//! Agent turn loop: drive one or more owned entities, persistently.
//!
//! `hakurei-agent` is an autonomous entity — it connects to the server and acts
//! like a real player/NPC, infusing life into the world (issue #52). The loop
//! runs until the battle ends, an idle stall is detected (15s no state change),
//! or (in `Bounded` mode) a turn cap is reached. `Daemon` mode runs
//! indefinitely — that is the "always-on NPC" behavior.

use std::time::Duration;

use anyhow::Result;
use tokio_stream::StreamExt;

use crate::client::{BattleClient, is_ours};
use crate::command::EntityId;
use crate::policy::DecidePolicy;
use crate::view::WorldView;

/// How long an agent stays alive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentMode {
    /// Run until the battle ends, the stream closes, or a 15s stall is seen.
    /// This is the persistent-NPC / always-on behavior.
    Daemon,
    /// Like `Daemon`, but stop after observing `cap` of our own turns. Used by
    /// the playtest harness for bounded matches.
    Bounded { cap: u32 },
}

/// Outcome of one agent's participation in a battle.
#[derive(Debug, Clone, Default)]
pub struct AgentOutcome {
    /// Commands the policy produced and we attempted to apply.
    pub commands: u32,
    /// Commands the sim accepted.
    pub accepted: u32,
    /// Commands the sim rejected.
    pub denied: u32,
    /// Last tick observed before the battle ended or we were capped.
    pub last_tick: u64,
    /// Whether the battle reached a winner while we were watching.
    pub winner: Option<u32>,
}

/// Run an agent against a live server for the entities in `ours`.
///
/// On each `TurnStarted` for one of `ours`, pace briefly (so the sim is not
/// flooded), ask the policy for a command, and apply it. Telemetry is
/// accumulated into [`AgentOutcome`].
pub async fn run_agent(
    client: &mut BattleClient,
    policy: &dyn DecidePolicy,
    ours: &[EntityId],
    mode: AgentMode,
    pace_ms: u64,
) -> Result<AgentOutcome> {
    let mut stream_client = client.clone();
    let mut stream = stream_client.subscribe().await?;
    let mut outcome = AgentOutcome::default();
    let mut turns_seen: u32 = 0;

    loop {
        let next = tokio::time::timeout(Duration::from_secs(15), stream.next()).await;
        let frame = match next {
            Ok(f) => f,
            Err(_) => {
                // No frame for 15s: the battle is stalled (no state change).
                // End rather than block forever — a persistent agent notices
                // when the world has gone quiet.
                break;
            }
        };
        let world = match frame {
            Some(Ok(w)) => w,
            Some(Err(_)) => break,
            None => break,
        };
        outcome.last_tick = world.tick;
        outcome.winner = world.winner;
        if world.winner.is_some() {
            break;
        }
        let active = world.active_entity;
        if !is_ours(active, ours) {
            continue;
        }
        turns_seen += 1;
        if let AgentMode::Bounded { cap } = mode {
            if turns_seen > cap {
                break;
            }
        }
        if pace_ms > 0 {
            tokio::time::sleep(Duration::from_millis(pace_ms)).await;
        }
        let view = WorldView::from_proto(&world);
        let cmd = policy.decide(&view, active);
        outcome.commands += 1;
        match client.apply(cmd).await {
            Ok(true) => outcome.accepted += 1,
            Ok(false) => outcome.denied += 1,
            Err(_) => {
                // Unauthorized / not-our-entity (e.g. an AI-owned entity the
                // in-process driver controls). Skip and wait for the next frame.
                continue;
            }
        }
    }
    Ok(outcome)
}
