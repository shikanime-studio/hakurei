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
    /// The battle ended with nobody left alive.
    pub draw: bool,
}

/// Decide whether to act on a world frame, given whose turns we control and
/// the last `(tick, active_entity)` we already issued a command for.
///
/// Returns `Some(active)` when this is a genuinely new turn we own and have not
/// yet acted on this exact server state; `None` otherwise. The guard prevents
/// the **rejection-storm**: the gRPC `Watch` stream re-broadcasts the same
/// `WorldView` (identical `tick` + `active_entity`) on (re)subscribe and while
/// a command is in flight, and without this guard the agent issues a second
/// command for an already-advanced turn, which the sim rejects. Because the sim
/// increments `tick` on every accepted command, a real multi-action turn (e.g.
/// spend remaining AP after a Move) still produces a *new* `(tick, active)` and
/// is acted on again.
pub fn claim_turn(
    world: &WorldView,
    ours: &[EntityId],
    last_acted: Option<(u64, EntityId)>,
) -> Option<EntityId> {
    if world.winner.is_some() {
        return None;
    }
    let active = world.active_entity;
    if !is_ours(active, ours) {
        return None;
    }
    if last_acted == Some((world.tick, active)) {
        return None;
    }
    Some(active)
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
    // Last (tick, active) we already issued a command for; suppresses
    // re-broadcast frames so we never act twice on the same server state.
    let mut last_acted: Option<(u64, EntityId)> = None;

    loop {
        let next = tokio::time::timeout(Duration::from_secs(15), stream.next()).await;
        let frame = match next {
            Ok(f) => f,
            Err(_) => {
                // No frame for 15s. The Windows live harness showed the
                // Subscribe bridge can lag behind the in-process AI driver
                // (#110): the world HAS advanced but no frame arrived. Poll
                // GetWorldState directly; if that shows a fresh turn of ours,
                // act on it instead of giving up. A poll that also shows no
                // change AND no turn of ours pending means a genuine stall.
                let polled = match client.get_state().await {
                    Ok(w) => w,
                    Err(_) => break,
                };
                // Only treat it as a confirmed stall if the authoritative state
                // agrees the world is unchanged AND it is not still our turn to
                // act. If our entity is active (a denied command, or a slow
                // bridge that just hadn't delivered the turn frame yet) we MUST
                // retry rather than break — otherwise a single denied command
                // or one slow delivery ends the whole campaign as a false stall.
                let view = WorldView::from_proto(&polled);
                // NOTE: entity id 0 (Reimu) is a *valid* player entity, so the
                // "active != 0" guard that was here was wrong — it forced a
                // false stall whenever Reimu was the active unit. Just check
                // ownership + battle-not-over.
                let still_ours = is_ours(view.active_entity, ours) && view.winner.is_none();
                if polled.tick == outcome.last_tick && last_acted.is_some() && !still_ours {
                    // Confirmed stall: authoritative state unchanged and no turn
                    // of ours pending — nothing more to do.
                    break;
                }
                // Retry path: wrap the fresh poll as a frame and continue.
                Some(Ok(polled))
            }
        };
        let world = match frame {
            Some(Ok(w)) => w,
            Some(Err(_)) => break,
            None => break,
        };
        outcome.last_tick = world.tick;
        outcome.winner = world.winner;
        // A draw names no winner: sudden death took the last units together.
        // Nothing follows it, so waiting for another frame would only time out.
        outcome.draw = world.winner.is_none() && world.entities.iter().all(|e| !e.alive);
        if world.winner.is_some() || outcome.draw {
            break;
        }
        // Materialize the local view once per frame (also used for decide).
        let view = WorldView::from_proto(&world);
        let active = match claim_turn(&view, ours, last_acted) {
            Some(a) => a,
            None => continue,
        };
        turns_seen += 1;
        if let AgentMode::Bounded { cap } = mode {
            if turns_seen > cap {
                break;
            }
        }
        if pace_ms > 0 {
            tokio::time::sleep(Duration::from_millis(pace_ms)).await;
        }
        let cmd = policy.decide(&view, active);
        outcome.commands += 1;
        match client.apply(cmd).await {
            Ok(true) => {
                outcome.accepted += 1;
                last_acted = Some((world.tick, active));
            }
            Ok(false) => {
                outcome.denied += 1;
                // The command was illegal/rejected and the tick did NOT
                // advance. We must NOT just block on `last_acted` here — that
                // would deadlock the agent on this (unchanged) turn forever
                // (#110 false-stall: a single rejected roll from RandomPolicy
                // left last_acted set, so claim_turn never fired again and the
                // 15s poll then force-broke the campaign). Instead, yield the
                // turn so the battle advances; only mark last_acted if the
                // yield itself is rejected (genuine stall).
                match client.end_turn().await {
                    Ok(true) => {
                        last_acted = None;
                    }
                    _ => {
                        last_acted = Some((world.tick, active));
                    }
                }
            }
            Err(_) => {
                // Unauthorized / not-our-entity (e.g. an AI-owned entity the
                // in-process driver controls). Skip and wait for the next frame.
                continue;
            }
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::WorldView;

    fn view(tick: u64, active: EntityId, winner: Option<u32>) -> WorldView {
        WorldView {
            tick,
            active_entity: active,
            width: 10,
            height: 10,
            winner,
            entities: vec![],
            declared: vec![],
        }
    }

    #[test]
    fn claim_turn_acts_on_our_fresh_turn() {
        let v = view(5, 0, None);
        assert_eq!(claim_turn(&v, &[0], None), Some(0));
    }

    #[test]
    fn claim_turn_skips_enemy_turn() {
        let v = view(5, 2, None);
        assert_eq!(claim_turn(&v, &[0], None), None);
    }

    #[test]
    fn claim_turn_skips_when_battle_over() {
        let v = view(5, 0, Some(1));
        assert_eq!(claim_turn(&v, &[0], None), None);
    }

    #[test]
    fn claim_turn_skips_rebroadcast_of_same_state() {
        // The rejection-storm root cause: the Watch stream re-sends the same
        // (tick, active) we already acted on. We must not act again.
        let v = view(7, 0, None);
        assert_eq!(claim_turn(&v, &[0], Some((7, 0))), None);
    }

    #[test]
    fn claim_turn_acts_again_when_tick_advances() {
        // A real accepted command advances the tick, so the next frame is new.
        let v = view(8, 0, None);
        assert_eq!(claim_turn(&v, &[0], Some((7, 0))), Some(0));
    }

    #[test]
    fn claim_turn_acts_again_when_active_changes() {
        let v = view(7, 1, None);
        assert_eq!(claim_turn(&v, &[1], Some((7, 0))), Some(1));
    }
}
