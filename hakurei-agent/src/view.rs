//! Thin client-side view of the world, fed to a [`DecidePolicy`](crate::policy::DecidePolicy).
//!
//! `WorldView` is the projection an agent receives each turn. It is derived
//! from the gRPC `World` snapshot so no server internals leak into policy code.

use hakurei_core::world::types::{Command, EntityId, World};
use hakurei_server::world::EntityState;

/// Per-entity view exposed to policies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityView {
    pub id: EntityId,
    pub faction: u32,
    pub x: i32,
    pub y: i32,
    pub hp: u32,
    pub max_hp: u32,
    pub ap: u32,
    pub mp: u32,
    pub alive: bool,
}

/// The world as seen by an agent on its turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldView {
    pub tick: u64,
    pub active_entity: EntityId,
    pub width: i32,
    pub height: i32,
    pub winner: Option<u32>,
    pub entities: Vec<EntityView>,
}

impl WorldView {
    /// Build a `WorldView` from a gRPC `World` snapshot.
    pub fn from_proto(w: &hakurei_server::world::World) -> Self {
        WorldView {
            tick: w.tick,
            active_entity: w.active_entity,
            width: w.width as i32,
            height: w.height as i32,
            winner: w.winner,
            entities: w
                .entities
                .iter()
                .map(|e: &EntityState| EntityView {
                    id: e.id,
                    faction: e.faction,
                    x: e.pos.as_ref().map(|c| c.x).unwrap_or(0),
                    y: e.pos.as_ref().map(|c| c.y).unwrap_or(0),
                    hp: e.hp,
                    max_hp: e.max_hp,
                    ap: e.ap,
                    mp: e.mp,
                    alive: e.alive,
                })
                .collect(),
        }
    }

    /// Convert this view back into a full `hakurei_core::World` so a policy can
    /// reuse the in-process `ai::decide` for parity (ScriptedPolicy).
    pub fn to_world(&self) -> World {
        let mut world = World::new(self.width, self.height);
        world.tick = self.tick;
        world.active_entity = self.active_entity;
        world.winner = self.winner;
        for e in &self.entities {
            use hakurei_core::world::grid::Coord;
            world.spawn_entity(e.id, 0, e.faction, Coord::new(e.x, e.y));
            let ent = world.entities.get_mut(&e.id).expect("just spawned");
            ent.hp = e.hp;
            ent.max_hp = e.max_hp;
            ent.ap = e.ap;
            ent.mp = e.mp;
            ent.alive = e.alive;
        }
        world
    }
}

/// Convenience: extract the entity ids that are enemies of `entity`.
pub fn enemies_of(view: &WorldView, entity: EntityId) -> Vec<EntityId> {
    let me = view.entities.iter().find(|e| e.id == entity);
    match me {
        Some(m) => view
            .entities
            .iter()
            .filter(|e| e.alive && e.faction != m.faction)
            .map(|e| e.id)
            .collect(),
        None => Vec::new(),
    }
}

/// Build a `Command::Move` path of length `steps` from `actor`'s position.
/// Used by the random/scripted fallbacks; the server validates legality.
pub fn simple_walk(view: &WorldView, actor: EntityId, steps: usize) -> Command {
    let me = match view.entities.iter().find(|e| e.id == actor) {
        Some(m) => m,
        None => return Command::EndTurn,
    };
    let mut path = Vec::new();
    let (mut x, mut y) = (me.x, me.y);
    for _ in 0..steps {
        if x + 1 < view.width {
            x += 1;
        } else if y + 1 < view.height {
            y += 1;
        } else {
            break;
        }
        path.push(hakurei_core::world::grid::Coord::new(x, y));
    }
    if path.is_empty() {
        Command::EndTurn
    } else {
        Command::Move { actor, path }
    }
}
