//! WorldActor seam tests (ADR-003).
//!
//! Exercises the Kameo actor wrapping the combat `World`: Apply commands via
//! `ask`, verify events and broadcast fan-out, read snapshots.

use hakurei_core::world::actor::{Apply, NoCheckpoint, Snapshot, Subscribe, WorldActor};
use hakurei_core::world::{CIRNO, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU};
use hakurei_core::world::{Command, Coord, Event, World};
use kameo::actor::Spawn;

fn two_entity_world() -> World {
    let mut w = World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    w
}

fn spawn(world: World) -> kameo::actor::ActorRef<WorldActor> {
    WorldActor::spawn((world, Box::new(NoCheckpoint)))
}

#[tokio::test]
async fn actor_apply_legal_command_returns_events() {
    let actor = spawn(two_entity_world());
    let events: Vec<Event> = actor
        .ask(Apply {
            command: Command::Move {
                actor: 0,
                path: vec![Coord::new(1, 0)],
            },
        })
        .await
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::Moved { .. })));
    assert!(events.contains(&Event::Stepped));
}

#[tokio::test]
async fn actor_apply_illegal_command_returns_rejected() {
    let actor = spawn(two_entity_world());
    let events: Vec<Event> = actor
        .ask(Apply {
            command: Command::ApplySpellcard {
                caster: 0,
                card_index: 99,
                target: Coord::new(1, 1),
            },
        })
        .await
        .unwrap();
    assert_eq!(events, vec![Event::Rejected]);
}

#[tokio::test]
async fn actor_snapshot_reflects_tick() {
    let actor = spawn(two_entity_world());
    let snap = actor.ask(Snapshot).await.unwrap();
    assert_eq!(snap.tick, 0);
    assert_eq!(snap.active_entity, 0);
    assert_eq!(snap.entity_count, 2);

    let _: Vec<Event> = actor
        .ask(Apply {
            command: Command::EndTurn,
        })
        .await
        .unwrap();
    let snap = actor.ask(Snapshot).await.unwrap();
    assert_eq!(snap.tick, 1);
    assert_eq!(snap.active_entity, 1);
}

#[tokio::test]
async fn actor_broadcast_events_to_subscribers() {
    let actor = spawn(two_entity_world());
    let mut rx = actor.ask(Subscribe).await.unwrap();
    let _: Vec<Event> = actor
        .ask(Apply {
            command: Command::EndTurn,
        })
        .await
        .unwrap();

    let (tick, event) = tokio::time::timeout(std::time::Duration::from_millis(100), rx.recv())
        .await
        .expect("timed out waiting for broadcast")
        .expect("broadcast channel closed");
    assert!(matches!(event, Event::TurnEnded { next_entity: 1 }));
    assert!(
        tick >= 1,
        "broadcast event must carry an authoritative tick"
    );
}
