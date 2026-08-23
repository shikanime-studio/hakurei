//! Server-side AI driver for non-player entities.
//!
//! Subscribes to the `WorldActor` event broadcast; whenever an AI-controlled
//! entity's turn starts, it pauses briefly (so the human sees the turn
//! change), then asks the pure `ai::decide` policy for a command and applies
//! it through the same `Apply` seam as a human client.
//!
//! `ai_controlled` is the single-player-demo gate (all Mountain entities are
//! AI). Issue #15 replaces it with an ownership-registry lookup.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use hakurei_core::world::actor::{Apply, OwnerOf, Snapshot, Subscribe, WorldActor};
use hakurei_core::world::{Event, Owner};
use kameo::actor::ActorRef;

use crate::obs;
use crate::world_impl::rebuild_world_from_snapshot;

/// Whether an entity is driven by the server-side AI rather than a human
/// client. Delegates to the ownership registry (issue #15) instead of the old
/// faction constant.
pub async fn ai_controlled(actor: &ActorRef<WorldActor>, entity: u32) -> bool {
    matches!(actor.ask(OwnerOf { entity }).await, Ok(Owner::Ai))
}

/// Spawn a background driver that plays AI-controlled entities.
///
/// Captures a generation token at spawn; `reset` bumps the shared epoch so any
/// older driver stops itself on its next turn check (issue #12).
pub fn spawn_ai_driver(actor: ActorRef<WorldActor>, epoch: Arc<AtomicU64>) {
    // Bump the epoch so any PRIOR driver invalidates itself, then capture
    // the NEW value as this driver's generation. The original fetch_add(1)
    // captured the PRE-bump value, so every driver's own guard read
    // generation=old while epoch=new — it self-terminated on its first AI
    // turn and the game soft-locked whenever an AI entity became active
    // (found by live adversarial playtest).
    let generation = epoch.fetch_add(1, Ordering::SeqCst) + 1;
    tokio::spawn(async move {
        let metrics = obs::metrics();
        let mut rx = match actor.ask(Subscribe).await {
            Ok(rx) => rx,
            Err(e) => {
                tracing::error!(error = %e, "ai: subscribe failed");
                metrics.errors.add(1, &[obs::kv("op", "ai_subscribe")]);
                return;
            }
        };
        while let Ok((_, event)) = rx.recv().await {
            match event {
                Event::TurnStarted { entity, .. } => {
                    // Check whether this entity is AI-controlled before acting.
                    let snap = match actor.ask(Snapshot).await {
                        Ok(s) => s,
                        Err(e) => {
                            tracing::error!(error = %e, "ai: snapshot failed");
                            metrics.errors.add(1, &[obs::kv("op", "ai_snapshot")]);
                            continue;
                        }
                    };
                    let Some(ent) = snap.entities.iter().find(|e| e.id == entity) else {
                        continue;
                    };
                    // Dead entities get no turn: skip before sleeping or
                    // re-snapshotting (also keeps this lookup load-bearing).
                    if !ent.alive {
                        continue;
                    }
                    if !ai_controlled(&actor, entity).await {
                        continue;
                    }
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    let snap = match actor.ask(Snapshot).await {
                        Ok(s) => s,
                        Err(e) => {
                            tracing::error!(error = %e, "ai: snapshot failed");
                            metrics.errors.add(1, &[obs::kv("op", "ai_snapshot")]);
                            continue;
                        }
                    };
                    let world = rebuild_world_from_snapshot(snap);
                    if world.winner.is_some() {
                        continue;
                    }
                    // Epoch guard: if a Reset happened, stop double-acting
                    // instead of issuing commands for a stale battle (issue #12).
                    if epoch.load(Ordering::SeqCst) != generation {
                        break;
                    }
                    let command = hakurei_core::world::ai::decide(&world, entity);
                    tracing::debug!(entity, command = ?command, "ai: playing turn");
                    let _ = actor.ask(Apply { command }).await;
                }
                Event::BattleEnded { winner } => {
                    // Battle over — count it and stop driving.
                    metrics
                        .battles_ended
                        .add(1, &[obs::kv("winner_faction", winner as i64)]);
                    break;
                }
                _ => {}
            }
        }
    });
}
