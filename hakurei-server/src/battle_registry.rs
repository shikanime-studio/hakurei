//! Battle registry (#84, S1): spawn and track independent battle instances.
//!
//! The scalability ladder (docs/design/scalability.md S1) removes the single
//! `WorldActor` serialization point: each battle gets its own actor + epoch,
//! so two matches interleave without cross-talk. This slice ships the
//! registry + isolation proof; wiring per-RPC battle routing (proto changes)
//! is the follow-up tracked on #84.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use hakurei_core::world::actor::{NoCheckpoint, WorldActor};
use kameo::actor::{ActorRef, Spawn as _};

/// One isolated battle: its own authoritative actor and reset epoch.
#[derive(Clone)]
pub struct BattleHandle {
    pub id: u64,
    pub actor: ActorRef<WorldActor>,
    pub epoch: Arc<AtomicU64>,
    /// #214: the subject whose `SelectCharacter` spawned this battle. Only
    /// the creator may reset it — a bearer token alone must not be enough to
    /// tear down someone else's match.
    pub creator: String,
}

/// Registry of live battles. Clone-friendly (shared inner state), like the
/// service structs.
#[derive(Clone, Default)]
pub struct BattleRegistry {
    next_id: Arc<AtomicU64>,
    battles: Arc<Mutex<HashMap<u64, BattleHandle>>>,
}

impl BattleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Spawn a new battle from a prebuilt world and register it. Each call
    /// yields an independent actor: commands to battle A never queue behind
    /// battle B. `creator` is the authenticated subject responsible (#214).
    pub fn spawn_battle(
        &self,
        world: hakurei_core::world::types::World,
        creator: impl Into<String>,
    ) -> BattleHandle {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let epoch = Arc::new(AtomicU64::new(0));
        let actor = WorldActor::spawn((world, Box::new(NoCheckpoint)));
        let handle = BattleHandle {
            id,
            actor,
            epoch,
            creator: creator.into(),
        };
        self.battles.lock().unwrap().insert(id, handle.clone());
        handle
    }

    pub fn get(&self, id: u64) -> Option<BattleHandle> {
        self.battles.lock().unwrap().get(&id).cloned()
    }

    /// Drop a finished battle (players left / winner declared and reported).
    pub fn remove(&self, id: u64) -> bool {
        self.battles.lock().unwrap().remove(&id).is_some()
    }

    pub fn len(&self) -> usize {
        self.battles.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.battles.lock().unwrap().is_empty()
    }
}

/// Battles spawned through the registry use core's NoCheckpoint; per-battle
/// persistence attaches in a later slice (ADR-004).

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::grid::Coord;
    use hakurei_core::world::types::{Command, Event};
    use hakurei_core::world::{CIRNO, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU};

    async fn two_isolated_battles() -> (BattleRegistry, BattleHandle, BattleHandle) {
        let reg = BattleRegistry::new();
        let mk_world = |a: Coord, b: Coord| {
            let mut w = hakurei_core::world::types::World::new(10, 10);
            w.spawn_entity(0, REIMU, FACTION_HAKUREI, a);
            w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, b);
            w
        };
        let a = reg.spawn_battle(mk_world(Coord::new(0, 0), Coord::new(3, 0)), "dev");
        let b = reg.spawn_battle(mk_world(Coord::new(5, 5), Coord::new(7, 7)), "dev");
        (reg, a, b)
    }

    #[tokio::test]
    async fn battles_advance_independently() {
        let (reg, a, b) = two_isolated_battles().await;

        // Advance battle A twice; battle B must still be at tick 0.
        for _ in 0..2 {
            let _: Vec<Event> = a
                .actor
                .ask(hakurei_core::world::actor::Apply {
                    command: Command::EndTurn,
                })
                .await
                .expect("apply A");
        }

        let snap_b: hakurei_core::world::actor::WorldSnapshot = b
            .actor
            .ask(hakurei_core::world::actor::Snapshot)
            .await
            .unwrap();
        assert_eq!(snap_b.tick, 0, "battle B untouched by battle A's turns");

        // And vice versa: B advances once, A's tick stays ahead.
        let _: Vec<Event> = b
            .actor
            .ask(hakurei_core::world::actor::Apply {
                command: Command::EndTurn,
            })
            .await
            .expect("apply B");
        let snap_a: hakurei_core::world::actor::WorldSnapshot = a
            .actor
            .ask(hakurei_core::world::actor::Snapshot)
            .await
            .unwrap();
        assert_eq!(snap_a.tick, 2);
        assert_eq!(reg.len(), 2);
    }

    #[tokio::test]
    async fn registry_remove_drops_finished_battle() {
        let (reg, _, b) = two_isolated_battles().await;
        assert!(reg.remove(b.id));
        assert!(!reg.remove(b.id), "double-remove is false");
        assert!(reg.get(b.id).is_none());
        assert_eq!(reg.len(), 1);
    }

    /// #214: the handle records its creator — the only subject allowed to
    /// reset the battle. `spawn_battle` callers must not be able to omit it.
    #[tokio::test]
    async fn handle_records_creator_subject() {
        let reg = BattleRegistry::new();
        let w = hakurei_core::world::types::World::new(4, 4);
        let a = reg.spawn_battle(w.clone(), "alice");
        let b = reg.spawn_battle(w, "bob");
        assert_eq!(a.creator, "alice");
        assert_eq!(b.creator, "bob");
        assert_ne!(a.creator, b.creator);
    }

    #[tokio::test]
    async fn concurrent_interleaving_no_cross_talk() {
        let (reg, a, b) = two_isolated_battles().await;
        // Interleave applies across both actors concurrently; each battle's
        // tick must equal only its own EndTurn count.
        let fa = a.actor.ask(hakurei_core::world::actor::Apply {
            command: Command::EndTurn,
        });
        let fb = b.actor.ask(hakurei_core::world::actor::Apply {
            command: Command::EndTurn,
        });
        let (ra, rb) = tokio::join!(fa, fb);
        assert!(ra.is_ok() && rb.is_ok());

        let ta: hakurei_core::world::actor::WorldSnapshot = a
            .actor
            .ask(hakurei_core::world::actor::Snapshot)
            .await
            .unwrap();
        let tb: hakurei_core::world::actor::WorldSnapshot = b
            .actor
            .ask(hakurei_core::world::actor::Snapshot)
            .await
            .unwrap();
        assert_eq!(ta.tick, 1);
        assert_eq!(tb.tick, 1);
        drop(reg);
    }
}
