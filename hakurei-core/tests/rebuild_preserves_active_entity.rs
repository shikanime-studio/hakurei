//! Regression test for issue #56: rebuilding a world from a snapshot must
//! preserve the snapshot's active entity.
//!
//! `World::spawn_entity` seeds `active_entity` with the first id it inserts.
//! The server AI driver rebuilds a `World` from a snapshot every turn; if the
//! rebuild restores `active_entity` before the spawn loop, the first spawned
//! id clobbers it and `ai::decide` sees `actor != active_entity`, returning
//! `EndTurn` for every AI entity forever — a battle-wide stalemate.

use hakurei_content::find_scenario;
use hakurei_core::world::actor::{NoCheckpoint, Snapshot, WorldActor};
use hakurei_core::world::{Command, World, ai::decide, grid::Coord};
use kameo::actor::{ActorRef, Spawn};

async fn snapshot_of(world: &World) -> hakurei_core::world::actor::WorldSnapshot {
    let actor: ActorRef<WorldActor> = WorldActor::spawn((world.clone(), Box::new(NoCheckpoint)));
    let snap: hakurei_core::world::actor::WorldSnapshot =
        actor.ask(Snapshot).await.expect("snapshot");
    snap
}

/// Mirror of `hakurei_server::world_impl::rebuild_world_from_snapshot`.
fn rebuild(snap: &hakurei_core::world::actor::WorldSnapshot) -> World {
    let mut world = World::new(snap.width, snap.height);
    for e in &snap.entities {
        world.spawn_entity(e.id, e.class, e.faction, Coord::new(e.x, e.y));
        let ent = world.entities.get_mut(&e.id).unwrap();
        ent.hp = e.hp;
        ent.max_hp = e.max_hp;
        ent.ap = e.ap;
        ent.mp = e.mp;
        ent.alive = e.alive;
        ent.statuses = e.statuses.clone();
    }
    // The fix under test: restore AFTER spawning, not before.
    world.active_entity = snap.active_entity;
    world
}

#[tokio::test]
async fn rebuilt_world_keeps_active_entity() {
    let built = find_scenario("scarlet_devil_mansion")
        .build()
        .expect("valid");
    let snap = snapshot_of(&built).await;
    let rebuilt = rebuild(&snap);
    assert_eq!(rebuilt.active_entity, snap.active_entity);
}

#[tokio::test]
async fn boss_acts_when_rebuilt_active_entity_matches() {
    // Make the boss (entity 2) active in the snapshot, rebuild with the
    // restore-after-spawn ordering, and confirm decide() produces an action.
    let mut built = find_scenario("scarlet_devil_mansion")
        .build()
        .expect("valid");
    built.active_entity = 2;
    let snap = snapshot_of(&built).await;
    let rebuilt = rebuild(&snap);
    let cmd = decide(&rebuilt, 2);
    assert_ne!(cmd, Command::EndTurn, "active boss must act after rebuild");
}
