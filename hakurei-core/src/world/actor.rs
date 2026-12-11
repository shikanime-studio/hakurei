//! Kameo actor wrapping the authoritative `World` (ADR-003).
//!
//! The actor owns the held `World` and delegates to the pure `step` function.
//! Events from every `Apply` fan out via a `broadcast::Sender<Event>`, so
//! `Watch` subscribers get live deltas. The `step` seam stays pure and
//! actor-independent.

use std::collections::VecDeque;

use kameo::actor::ActorRef;
use kameo::error::Infallible;
use kameo::messages;
use tokio::sync::broadcast;

use crate::world::ownership::{Owner, OwnershipRegistry};
use crate::world::types::{Command, EntityId, Event, FactionId, StatusKind, World};

/// #182: how many recent accepted transitions the actor retains for
/// rollback/reconcile. Bounded so an adversarial (or merely long) session
/// cannot grow the authoritative history without limit; a client whose
/// desync point falls out of the window must do a full snapshot resync.
pub const ROLLBACK_HISTORY: usize = 64;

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

/// Reply for `Rollback` (#182): the authoritative snapshot at the rewound
/// tick, or `TooOld` when the requested tick has fallen out of the retained
/// history window (the client must resync from a fresh full snapshot).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, kameo::Reply)]
pub enum RollbackOutcome {
    /// The world was rewound to `to_tick`; carries the restored snapshot.
    Reverted(WorldSnapshot),
    /// `to_tick` is older than the oldest retained transition (or newer than
    /// the current tick). `oldest` is the earliest rewound-able tick.
    TooOld { oldest: u64 },
}

/// Reply for `Reconcile` (#182): the outcome of reconciling a client that
/// claims to sit at `client_tick` with `client_commands` locally applied.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, kameo::Reply)]
pub struct ReconcileReport {
    /// Authoritative state after re-simulating ONLY the authoritative
    /// command log since `client_tick`. Client-supplied commands are never
    /// applied — a forged command cannot influence this state.
    pub authoritative: WorldSnapshot,
    /// Indices into the client's command list that the authoritative log
    /// does not contain at that position (forged, reordered, or invented).
    pub rejected: Vec<usize>,
    /// The client's tick fell outside the retained history (or ahead of the
    /// authoritative clock): the report is unverifiable and the client must
    /// do a full snapshot resync.
    pub resync_required: bool,
}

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
///
/// #182: also retains a bounded ring of accepted transitions
/// (`(tick-before, world-before, command)`) so the server can roll the world
/// back to any tick inside the window and re-simulate — the substrate for
/// desync reconcile. Client commands are only ever *validated* against this
/// log, never replayed from it.
pub struct WorldActor {
    world: World,
    event_tx: broadcast::Sender<(u64, Event)>,
    checkpoint: Box<dyn Checkpoint>,
    ownership: OwnershipRegistry,
    /// Accepted transitions, oldest first. Each entry is the world state
    /// BEFORE its command was applied, tagged with the tick that state
    /// carried (so `rollback(t)` restores the state stored on the entry
    /// tagged with tick `t`).
    history: VecDeque<(u64, World, Command)>,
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
            history: VecDeque::new(),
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
        let pre_tick = owned.tick;
        let pre_world = owned.clone();
        let (new_world, events) = crate::world::step(owned, command.clone());
        self.world = new_world;
        let tick = self.world.tick;
        for event in &events {
            let _ = self.event_tx.send((tick, event.clone()));
        }
        // Checkpoint after every *accepted* Apply (ADR-004). A rejected
        // command leaves the world unchanged, so saving it is wasted work and
        // pollutes the snapshot with a no-op turn (issue #13).
        if !(events.len() == 1 && matches!(events[0], Event::Rejected)) {
            // #182: only accepted transitions enter the rollback history —
            // a rejected command never mutated the world, so there is
            // nothing to roll back through.
            self.record(pre_tick, pre_world, command);
            self.checkpoint.save(&self.snapshot());
        }
        events
    }

    /// #182: push one accepted transition onto the bounded rollback ring.
    fn record(&mut self, tick: u64, world: World, command: Command) {
        self.history.push_back((tick, world, command));
        while self.history.len() > ROLLBACK_HISTORY {
            self.history.pop_front();
        }
    }

    /// Earliest tick the world can be rewound to (oldest retained pre-state;
    /// the current tick when nothing is retained).
    fn oldest_tick(&self) -> u64 {
        self.history
            .front()
            .map(|(t, _, _)| *t)
            .unwrap_or(self.world.tick)
    }

    /// Rewind the authoritative world to `to_tick`, dropping every accepted
    /// command applied after it (#182 rollback path). Checkpoints the
    /// rewound state so persistence follows the authoritative clock.
    #[message]
    pub fn rollback(&mut self, to_tick: u64) -> RollbackOutcome {
        if to_tick > self.world.tick {
            return RollbackOutcome::TooOld {
                oldest: self.oldest_tick(),
            };
        }
        if to_tick == self.world.tick {
            return RollbackOutcome::Reverted(self.snapshot());
        }
        match self.history.iter().position(|(t, _, _)| *t == to_tick) {
            Some(idx) => {
                let (_, world, _) = self.history[idx].clone();
                self.world = world;
                // Entries from `idx` on are the dropped transitions; the
                // retained ones (ticks < to_tick) stay rewound-able.
                self.history.truncate(idx);
                self.checkpoint.save(&self.snapshot());
                RollbackOutcome::Reverted(self.snapshot())
            }
            None => RollbackOutcome::TooOld {
                oldest: self.oldest_tick(),
            },
        }
    }

    /// Reconcile a client that claims to sit at `client_tick` with
    /// `client_commands` locally applied (#182 desync path).
    ///
    /// The server rolls back to `client_tick`, re-simulates ONLY the
    /// authoritative command log since that tick, and validates the client's
    /// list positionally against it: any client command the authoritative
    /// log does not contain at that position is forged and reported in
    /// `rejected`. Client commands are never applied — a forged command
    /// cannot influence the authoritative state, and the replay restores the
    /// world to exactly its pre-reconcile state (determinism, ADR-002).
    #[message]
    pub fn reconcile(
        &mut self,
        client_tick: u64,
        client_commands: Vec<Command>,
    ) -> ReconcileReport {
        let unverifiable = client_tick > self.world.tick
            || (client_tick < self.world.tick
                && !self.history.iter().any(|(t, _, _)| *t == client_tick));
        if unverifiable {
            // Outside the retained window: nothing to replay against. The
            // client must resync from a fresh full snapshot; every command
            // it claims is unverifiable.
            return ReconcileReport {
                authoritative: self.snapshot(),
                rejected: (0..client_commands.len()).collect(),
                resync_required: true,
            };
        }
        // Authoritative commands the client missed: every accepted
        // transition applied at or after the tick the client last saw.
        let missed: Vec<Command> = self
            .history
            .iter()
            .filter(|(t, _, _)| *t >= client_tick)
            .map(|(_, _, c)| c.clone())
            .collect();
        // Roll back to the client's tick (drop the missed transitions), then
        // re-simulate ONLY the authoritative log.
        if client_tick < self.world.tick {
            let idx = self
                .history
                .iter()
                .position(|(t, _, _)| *t == client_tick)
                .expect("tick presence checked above");
            let (_, world, _) = self.history[idx].clone();
            self.world = world;
            self.history.truncate(idx);
        }
        for command in &missed {
            let pre_tick = self.world.tick;
            let pre_world = self.world.clone();
            let (next, events) = crate::world::step(self.world.clone(), command.clone());
            let rejected = matches!(events.as_slice(), [Event::Rejected]);
            self.world = next;
            if rejected {
                // Deterministic replay must never reject an accepted
                // command; if it ever does, the log is untrustworthy and the
                // client must resync.
                return ReconcileReport {
                    authoritative: self.snapshot(),
                    rejected: (0..client_commands.len()).collect(),
                    resync_required: true,
                };
            }
            self.record(pre_tick, pre_world, command.clone());
        }
        // Positional validation of the client's view: legitimate commands
        // match the authoritative log at the same position; anything else
        // (invented, reordered, or extra) is forged.
        let rejected = client_commands
            .iter()
            .enumerate()
            .filter(|(i, c)| missed.get(*i).is_none_or(|m| m != *c))
            .map(|(i, _)| i)
            .collect();
        ReconcileReport {
            authoritative: self.snapshot(),
            rejected,
            resync_required: false,
        }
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
        // #182: a reset world has no predecessor — the rollback window from
        // the previous battle is meaningless and must not leak across.
        self.history.clear();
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
