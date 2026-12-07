//! Kameo actor wrapping the authoritative `World` (ADR-003).
//!
//! The actor owns the held `World` and delegates to the pure `step` function.
//! Events from every `Apply` fan out via a `broadcast::Sender<Event>`, so
//! `Watch` subscribers get live deltas. The `step` seam stays pure and
//! actor-independent.

use kameo::actor::ActorRef;
use kameo::error::Infallible;
use kameo::messages;
use tokio::sync::broadcast;

use crate::world::ownership::{Owner, OwnershipRegistry};
use crate::world::types::{Command, EntityId, Event, FactionId, StatusKind, World};

/// Per-entity snapshot for the thin-client projection.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, kameo::Reply)]
pub struct EntitySnapshot {
    pub id: u32,
    pub class: u32,
    pub faction: u32,
    pub x: i32,
    pub y: i32,
    pub hp: u32,
    pub max_hp: u32,
    pub ap: u32,
    pub mp: u32,
    pub alive: bool,
    pub statuses: Vec<StatusKind>,
    /// Cast capability projection (issue #49): lets standalone AI clients pick
    /// a castable card without the full `character::Spellcard` type.
    pub spellcard_set: Vec<crate::world::types::SpellcardCap>,
    /// #282 postmortem counters (ride snapshots so the HUD can read them at
    /// battle end).
    pub damage_dealt: u32,
    pub damage_taken: u32,
    pub idle_ap_turns: u32,
    /// #304: idle-cause split. `default` keeps pre-#304 checkpoints
    /// deserializable (additive-field snapshot compat).
    #[serde(default)]
    pub idle_ap_starved_turns: u32,
    #[serde(default)]
    pub idle_ap_banked_turns: u32,
}

/// Snapshot of the world state for read-only RPCs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, kameo::Reply)]
pub struct WorldSnapshot {
    pub tick: u64,
    pub active_entity: u32,
    pub entity_count: usize,
    pub width: i32,
    pub height: i32,
    pub winner: Option<FactionId>,
    pub entities: Vec<EntitySnapshot>,
}

/// Reply for `Apply`: the resulting events (empty vec = the command was
/// rejected, the single event is `Event::Rejected`).
pub type ApplyResult = Vec<Event>;

/// Optional persistence hook (ADR-004). When `Some`, the actor checkpoints
/// after every successful `Apply`. The trait keeps `hakurei-core` free of a
/// sqlx dependency — the server supplies the implementation.
pub trait Checkpoint: Send + Sync + 'static {
    fn save(&self, snap: &WorldSnapshot);
}

/// A no-op checkpoint that discards all saves.
pub struct NoCheckpoint;
impl Checkpoint for NoCheckpoint {
    fn save(&self, _: &WorldSnapshot) {}
}

/// The authoritative world actor (ADR-003). Owns the `World` and a broadcast
/// channel for event fan-out. The `step` function does all the logic; this
/// actor only holds state and routes messages.
pub struct WorldActor {
    world: World,
    event_tx: broadcast::Sender<(u64, Event)>,
    checkpoint: Box<dyn Checkpoint>,
    ownership: OwnershipRegistry,
}

impl WorldActor {
    /// Current tick (read-only liveness).
    pub fn tick(&self) -> u64 {
        self.world.tick
    }
}

impl kameo::Actor for WorldActor {
    type Args = (World, Box<dyn Checkpoint>);
    type Error = Infallible;

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let (world, checkpoint) = args;
        let ai_faction = crate::world::FACTION_MOUNTAIN;
        let entities: Vec<(EntityId, FactionId)> =
            world.entities.values().map(|e| (e.id, e.faction)).collect();
        let ownership = crate::world::ownership::seed_registry(&entities, ai_faction);
        let (event_tx, _) = broadcast::channel(256);
        Ok(WorldActor {
            world,
            event_tx,
            checkpoint,
            ownership,
        })
    }
}

#[messages]
impl WorldActor {
    /// Apply a command to the authoritative world. Returns the resulting
    /// events; broadcasts them to all subscribers. Checkpoints on success.
    #[message]
    pub async fn apply(&mut self, command: Command) -> ApplyResult {
        let placeholder = World::new(self.world.width, self.world.height);
        let owned = std::mem::replace(&mut self.world, placeholder);
        let (new_world, events) = crate::world::step(owned, command);
        self.world = new_world;
        let tick = self.world.tick;
        for event in &events {
            let _ = self.event_tx.send((tick, event.clone()));
        }
        // Checkpoint after every *accepted* Apply (ADR-004). A rejected
        // command leaves the world unchanged, so saving it is wasted work and
        // pollutes the snapshot with a no-op turn (issue #13).
        if !(events.len() == 1 && matches!(events[0], Event::Rejected)) {
            self.checkpoint.save(&self.snapshot());
        }
        events
    }

    /// Read-only snapshot of the current world tick + active entity.
    #[message]
    pub fn snapshot(&self) -> WorldSnapshot {
        let entities = self
            .world
            .entities
            .values()
            .map(|e| EntitySnapshot {
                id: e.id,
                class: e.class,
                faction: e.faction,
                x: e.pos.x,
                y: e.pos.y,
                hp: e.hp,
                max_hp: e.max_hp,
                ap: e.ap,
                mp: e.mp,
                alive: e.alive,
                statuses: e.statuses.clone(),
                damage_dealt: e.damage_dealt,
                damage_taken: e.damage_taken,
                idle_ap_turns: e.idle_ap_turns,
                idle_ap_starved_turns: e.idle_ap_starved_turns,
                idle_ap_banked_turns: e.idle_ap_banked_turns,
                spellcard_set: e
                    .spellcard_set
                    .iter()
                    .map(|c| crate::world::types::SpellcardCap {
                        ap_cost: c.ap_cost,
                        range: c.range,
                        effect: match c.effect {
                            crate::world::character::SpellEffect::Damage(_) => 0,
                            crate::world::character::SpellEffect::Freeze => 1,
                            crate::world::character::SpellEffect::Drain(_) => 2,
                            crate::world::character::SpellEffect::Push(_) => 3,
                            crate::world::character::SpellEffect::Pull(_) => 4,
                            crate::world::character::SpellEffect::Glyph { .. } => 5,
                        },
                        power: match c.effect {
                            crate::world::character::SpellEffect::Damage(n)
                            | crate::world::character::SpellEffect::Drain(n) => n,
                            // #172: displacement strength rides the power field.
                            crate::world::character::SpellEffect::Push(n)
                            | crate::world::character::SpellEffect::Pull(n) => n,
                            crate::world::character::SpellEffect::Glyph { damage, .. } => damage,
                            crate::world::character::SpellEffect::Freeze => 0,
                        },
                        aoe: match c.aoe {
                            crate::world::grid::AoeShape::Single => 0,
                            crate::world::grid::AoeShape::Cross => 1,
                            crate::world::grid::AoeShape::Radius(_) => 2,
                        },
                        aoe_radius: match c.aoe {
                            crate::world::grid::AoeShape::Radius(n) => n,
                            _ => 0,
                        },
                    })
                    .collect(),
            })
            .collect();
        WorldSnapshot {
            tick: self.world.tick,
            active_entity: self.world.active_entity,
            entity_count: self.world.entities.len(),
            width: self.world.width,
            height: self.world.height,
            winner: self.world.winner,
            entities,
        }
    }

    /// The owner of an entity (issue #15): `Owner::Ai` or a session subject.
    /// Drives the server-side AI gate and `Apply` authorization.
    #[message]
    pub fn owner_of(&self, entity: EntityId) -> Owner {
        self.ownership.owner_of(entity)
    }

    /// Rebind an entity to a new owner (issue #20 `SelectCharacter`).
    #[message]
    pub fn set_owner(&mut self, entity: EntityId, owner: Owner) {
        self.ownership.set(entity, owner);
    }

    /// Subscribe to the event broadcast. Returns a receiver that yields live
    /// `Event`s from subsequent `Apply` calls.
    #[message]
    pub fn subscribe(&self) -> broadcast::Receiver<(u64, Event)> {
        self.event_tx.subscribe()
    }

    /// Replace the world wholesale (battle reset). No events are broadcast —
    /// the client reconnects for a fresh snapshot and the server re-arms the
    /// AI driver. Checkpoint the fresh world so a restart after "Play Again"
    /// does not restore the pre-reset battle (issue #13).
    #[message]
    pub fn reset(&mut self, world: World) {
        self.world = world;
        let ai_faction = crate::world::FACTION_MOUNTAIN;
        let entities: Vec<(EntityId, FactionId)> = self
            .world
            .entities
            .values()
            .map(|e| (e.id, e.faction))
            .collect();
        self.ownership = crate::world::ownership::seed_registry(&entities, ai_faction);
        self.checkpoint.save(&self.snapshot());
    }
}
