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
        loop {
            let event = match rx.recv().await {
                Ok((_, event)) => event,
                // The receiver fell behind and the broadcast wrapped (events
                // were dropped). Unlike the gRPC bridge this must NOT end the
                // driver — just resync on the next chance. A single `Lagged`
                // used to silently kill the loop (the old `while let Ok(..)`
                // exited on any error), freezing the battle whenever an AI
                // entity became active under load (issue #49).
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(skipped = n, "ai: broadcast lagged; resyncing");
                    continue;
                }
                // Sender dropped: the world actor is gone. Stop driving.
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            };
            match event {
                Event::TurnStarted { entity, .. } => {
                    // Gate on AI-control FIRST. A dead AI entity must still
                    // yield its turn, or the battle freezes on a corpse (the
                    // turn never advances and no further `TurnStarted` is
                    // emitted) — issue #49. So we never skip an AI entity
                    // outright; we just end its turn when it is already dead.
                    if !ai_controlled(&actor, entity).await {
                        continue;
                    }
                    let snap = match actor.ask(Snapshot).await {
                        Ok(s) => s,
                        Err(e) => {
                            tracing::error!(error = %e, "ai: snapshot failed");
                            metrics.errors.add(1, &[obs::kv("op", "ai_snapshot")]);
                            continue;
                        }
                    };
                    let alive = snap
                        .entities
                        .iter()
                        .find(|e| e.id == entity)
                        .map(|e| e.alive)
                        .unwrap_or(false);
                    if alive {
                        // Pacing delay so a human watching sees the turn change
                        // (#49 live feel). Tunable via HAKUREI_AI_PACE_MS for
                        // headless/automated runs (playtest harness uses 0).
                        let pace = std::env::var("HAKUREI_AI_PACE_MS")
                            .ok()
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(600);
                        tokio::time::sleep(Duration::from_millis(pace)).await;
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
                        // instead of issuing commands for a stale battle (#12).
                        if epoch.load(Ordering::SeqCst) != generation {
                            break;
                        }
                        // #331: the policy plans a WHOLE turn (bosses may
                        // move+cast; see `plan_turn`). Apply the chain in
                        // order and ABORT at the first Rejected — the cast
                        // half of a composite assumes the opener's tile
                        // landed, so continuing past a rejection would cast
                        // from a tile the boss never reached. EndTurn always
                        // concludes the chain: the sim only advances on it
                        // (issue #49), so a truncated plan must not strand
                        // the turn on this entity.
                        for command in hakurei_core::world::ai::plan_turn(&world, entity) {
                            let events = match actor
                                .ask(Apply {
                                    command: command.clone(),
                                })
                                .await
                            {
                                Ok(events) => events,
                                // Actor gone (reset/teardown): nothing left
                                // to drive this turn.
                                Err(_) => break,
                            };
                            tracing::debug!(entity, command = ?command, "ai: played command");
                            if events
                                .iter()
                                .any(|e| matches!(e, hakurei_core::world::Event::Rejected))
                            {
                                break;
                            }
                        }
                    } else {
                        // Dead AI entity: just end the turn so the battle flows.
                        let _ = actor
                            .ask(Apply {
                                command: hakurei_core::world::Command::EndTurn,
                            })
                            .await;
                    }
                }
                Event::BattleEnded { winner } => {
                    // Battle over — count it and stop driving.
                    metrics
                        .battles_ended
                        .add(1, &[obs::kv("winner_faction", winner as i64)]);
                    break;
                }
                Event::Draw { .. } => {
                    // #267: terminal draw (mutual elimination) — the battle
                    // is over with no winner; stop driving without awarding.
                    metrics
                        .battles_ended
                        .add(1, &[obs::kv("winner_faction", -1)]);
                    break;
                }
                _ => {}
            }
        }
    });
}
