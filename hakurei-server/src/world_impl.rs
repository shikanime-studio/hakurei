//! WorldService implementation: the gRPC surface over the authoritative
//! `WorldActor` (ADR-003). Pure structure — this file only holds the
//! service type, its converters, and the `WorldService` trait impl; the AI
//! driver lives in `ai.rs` and server bootstrap in `bootstrap.rs`.

use std::pin::Pin;

use async_trait::async_trait;
use futures::Stream;
use hakurei_core::world::actor::{
    Apply, NoCheckpoint, OwnerOf, Reset, Snapshot, Subscribe, WorldActor, WorldSnapshot,
};
use hakurei_core::world::{
    CIRNO, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, MARISA, REIMU,
};
use hakurei_core::world::{Command, Coord, Event, World};
use kameo::actor::{ActorRef, Spawn};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Response, Status};
use tracing::Instrument;

use crate::auth;
use crate::obs;
use crate::persistence::Persistence;
use crate::world::world_service_server::{WorldService, WorldServiceServer};
use crate::world::{
    ApplyRequest, ApplyResponse, EntityState, KeepaliveRequest, KeepaliveResponse, ResetRequest,
    ResetResponse, WatchRequest, WatchResponse, World as ProtoWorld,
};

/// Adapter bridging `persistence::Persistence` → `Checkpoint` trait.
/// Spawns the async save on a background tokio task so the actor message
/// handler stays non-blocking.
struct PgCheckpoint {
    persistence: Persistence,
    runtime: tokio::runtime::Handle,
}

impl hakurei_core::world::actor::Checkpoint for PgCheckpoint {
    fn save(&self, snap: &WorldSnapshot) {
        let p = self.persistence.clone();
        let snap = snap.clone();
        // Fire-and-forget: persistence errors are non-critical (ADR-004).
        let _ = self.runtime.spawn(async move { p.save(&snap).await });
    }
}

/// The world service wraps the combat `WorldActor` (ADR-003), not the presence
/// tree. It holds one `ActorRef<WorldActor>` — the single authoritative sim
/// (ADR-001) — and routes gRPC calls to `ask(Apply)` / `ask(Snapshot)`.
#[derive(Clone)]
pub struct WorldServiceImpl {
    pub actor: ActorRef<WorldActor>,
    pub epoch: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl WorldServiceImpl {
    /// Spawn the single authoritative world. Connects to Postgres if
    /// `DATABASE_URL` is set (ADR-004); otherwise runs in-memory (dev mode).
    pub async fn new() -> Self {
        let persistence = Persistence::connect().await;
        let runtime = tokio::runtime::Handle::current();

        // Try loading a checkpoint; otherwise seed a fresh world.
        let world = if let Some(snap) = persistence.load().await {
            rebuild_world_from_snapshot(snap)
        } else {
            seed_world()
        };

        let checkpoint: Box<dyn hakurei_core::world::actor::Checkpoint> =
            if persistence.is_enabled() {
                Box::new(PgCheckpoint {
                    persistence,
                    runtime,
                })
            } else {
                Box::new(NoCheckpoint)
            };

        let actor = WorldActor::spawn((world, checkpoint));
        let epoch = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        Self { actor, epoch }
    }
}

impl WorldServiceImpl {
    /// The entity whose turn is currently active (used to authorize `EndTurn`).
    async fn active_entity(&self) -> u32 {
        match self.actor.ask(Snapshot).await {
            Ok(s) => s.active_entity,
            Err(_) => 0,
        }
    }

    /// Whether `entity` is owned by `subject` (issues #15/#20).
    async fn owns(&self, entity: u32, subject: &str) -> bool {
        match self.actor.ask(OwnerOf { entity }).await {
            Ok(owner) => owner == hakurei_core::world::ownership::Owner::Subject(subject.to_string()),
            Err(_) => false,
        }
    }
}

/// Rebuild a `World` from a deserialized `WorldSnapshot`.
pub(crate) fn rebuild_world_from_snapshot(snap: WorldSnapshot) -> World {
    let mut world = World::new(snap.width, snap.height);
    world.tick = snap.tick;
    world.active_entity = snap.active_entity;
    world.winner = snap.winner;
    for e in &snap.entities {
        world.spawn_entity(e.id, e.class, e.faction, Coord::new(e.x, e.y));
        let entity = world.entities.get_mut(&e.id).unwrap();
        entity.hp = e.hp;
        entity.max_hp = e.max_hp;
        entity.ap = e.ap;
        entity.mp = e.mp;
        entity.alive = e.alive;
        entity.statuses = e.statuses.clone();
    }
    world
}

/// Seed a 2v2 skirmish: Hakurei (Reimu) + Forest of Magic (Marisa) against
/// two Youkai Mountain Cirnos. Entities are 0..4 in `turn_order`.
pub(crate) fn seed_world() -> World {
    let mut world = World::new(10, 10);
    world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    world.spawn_entity(1, MARISA, FACTION_FOREST, Coord::new(1, 1));
    world.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(8, 8));
    world.spawn_entity(3, CIRNO, FACTION_MOUNTAIN, Coord::new(7, 9));
    world
}

/// Convert a core `WorldSnapshot` → proto entities.
fn snapshot_to_proto_entities(snap: &WorldSnapshot) -> Vec<EntityState> {
    snap.entities
        .iter()
        .map(|e| EntityState {
            id: e.id,
            class: e.class,
            faction: e.faction,
            pos: Some(crate::world::Coord { x: e.x, y: e.y }),
            hp: e.hp,
            max_hp: e.max_hp,
            ap: e.ap,
            mp: e.mp,
            alive: e.alive,
        })
        .collect()
}

fn convert_event(event: &Event, tick: u64) -> crate::world::Event {
    use crate::world::event::Kind;
    let kind = match event {
        Event::Stepped => Kind::Stepped(crate::world::Stepped {}),
        Event::Rejected => Kind::Rejected(crate::world::Rejected {}),
        Event::Damage { target, amount } => Kind::Damage(crate::world::Damage {
            target: *target,
            amount: *amount,
        }),
        Event::Moved {
            actor,
            from,
            to,
            mp_cost,
        } => Kind::Moved(crate::world::Moved {
            actor: *actor,
            from: Some(crate::world::Coord {
                x: from.x,
                y: from.y,
            }),
            to: Some(crate::world::Coord { x: to.x, y: to.y }),
            mp_cost: *mp_cost,
        }),
        Event::SpellCast {
            caster,
            card,
            target,
            ap_cost,
        } => Kind::SpellCast(crate::world::SpellCast {
            caster: *caster,
            card: *card,
            target: Some(crate::world::Coord {
                x: target.x,
                y: target.y,
            }),
            ap_cost: *ap_cost,
        }),
        Event::StatusApplied { target, status } => Kind::StatusApplied(crate::world::StatusApplied {
            target: *target,
            status: match status {
                hakurei_core::world::StatusKind::Frozen => crate::world::StatusKind::Frozen as i32,
            },
        }),
        Event::StatusEnded { target, status } => Kind::StatusEnded(crate::world::StatusEnded {
            target: *target,
            status: match status {
                hakurei_core::world::StatusKind::Frozen => crate::world::StatusKind::Frozen as i32,
            },
        }),
        Event::Died { entity } => Kind::Died(crate::world::Died { entity: *entity }),
        Event::TurnEnded { next_entity } => {
            Kind::TurnEnded(crate::world::TurnEnded { next_entity: *next_entity })
        }
        Event::TurnStarted { entity, ap, mp } => {
            Kind::TurnStarted(crate::world::TurnStarted { entity: *entity, ap: *ap, mp: *mp })
        }
        Event::BattleEnded { winner } => {
            Kind::BattleEnded(crate::world::BattleEnded { winner: *winner })
        }
        };
        crate::world::Event {
            tick,
            kind: Some(kind),
        }
}

fn convert_command(cmd: &crate::world::Command) -> Result<Command, Status> {
    use crate::world::command::Kind;
    let kind = cmd
        .kind
        .clone()
        .ok_or_else(|| Status::invalid_argument("command kind missing"))?;
    let command = match kind {
        Kind::ApplySpellcard(s) => Command::ApplySpellcard {
            caster: s.caster,
            card_index: s.card_index,
            target: Coord::new(
                s.target.as_ref().map(|c| c.x).unwrap_or(0),
                s.target.as_ref().map(|c| c.y).unwrap_or(0),
            ),
        },
        Kind::Move(m) => Command::Move {
            actor: m.actor,
            path: m.path.iter().map(|c| Coord::new(c.x, c.y)).collect(),
        },
        Kind::EndTurn(_) => Command::EndTurn,
    };
    Ok(command)
}

/// Stable label for a command, used in metrics and spans.
fn command_kind_name(cmd: &Command) -> &'static str {
    match cmd {
        Command::Move { .. } => "move",
        Command::ApplySpellcard { .. } => "cast",
        Command::EndTurn => "end_turn",
    }
}

#[async_trait]
impl WorldService for WorldServiceImpl {
    async fn keepalive(
        &self,
        _request: Request<KeepaliveRequest>,
    ) -> Result<Response<KeepaliveResponse>, Status> {
        let snap = self
            .actor
            .ask(Snapshot)
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        Ok(Response::new(KeepaliveResponse { tick: snap.tick }))
    }

    async fn apply(
        &self,
        request: Request<ApplyRequest>,
    ) -> Result<Response<ApplyResponse>, Status> {
        // OIDC-gated (ADR-006): the interceptor inserts the subject.
        let subject = auth::require_subject(&request)?;
        let req = request.into_inner();
        let proto_cmd = req
            .command
            .ok_or_else(|| Status::invalid_argument("command missing"))?;
        let command = convert_command(&proto_cmd)?;

        // Ownership-authorized Apply (issues #15/#20): the command's actor (or
        // caster) must be owned by the caller. A command for an entity the
        // caller does not control is rejected.
        let controlled = match &proto_cmd.kind {
            Some(crate::world::command::Kind::Move(m)) => m.actor,
            Some(crate::world::command::Kind::ApplySpellcard(s)) => s.caster,
            Some(crate::world::command::Kind::EndTurn(_)) => self.active_entity().await,
            None => 0,
        };
        if !self.owns(controlled, &subject).await {
            return Err(Status::permission_denied(format!(
                "entity {controlled} is not controlled by {subject}"
            )));
        }

        let kind = command_kind_name(&command);

        let events: Vec<Event> = self
            .actor
            .ask(Apply { command })
            .into_future()
            .instrument(tracing::info_span!("world.apply", kind))
            .await
            .map_err(|e| {
                tracing::error!(error = %e, kind, "apply failed");
                obs::metrics()
                    .errors
                    .add(1, &[obs::kv("op", "apply"), obs::kv("kind", kind)]);
                Status::internal(format!("actor error: {e}"))
            })?;

        obs::metrics().commands.add(1, &[obs::kv("kind", kind)]);
        // Events emitted by this Apply correspond to the post-Apply world tick.
        let tick = self
            .actor
            .ask(Snapshot)
            .await
            .map(|s| s.tick)
            .unwrap_or(0);
        let proto_events = events.iter().map(|e| convert_event(e, tick)).collect();
        Ok(Response::new(ApplyResponse {
            events: proto_events,
        }))
    }

    async fn reset(
        &self,
        request: Request<ResetRequest>,
    ) -> Result<Response<ResetResponse>, Status> {
        auth::require_subject(&request)?;
        self.actor
            .ask(Reset {
                world: seed_world(),
            })
            .into_future()
            .instrument(tracing::info_span!("world.reset"))
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        // Bump the epoch so any in-flight driver stops itself, then spawn a
        // fresh driver for the reset world (issue #12).
        self.epoch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        crate::ai::spawn_ai_driver(self.actor.clone(), self.epoch.clone());
        Ok(Response::new(ResetResponse {}))
    }

    type WatchStream = Pin<Box<dyn Stream<Item = Result<WatchResponse, Status>> + Send>>;

    async fn watch(
        &self,
        request: Request<WatchRequest>,
    ) -> Result<Response<Self::WatchStream>, Status> {
        auth::require_subject(&request)?;
        // Snapshot first, then subscribe to live events.
        let snap = self
            .actor
            .ask(Snapshot)
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;

        let snapshot_msg = WatchResponse {
            body: Some(crate::world::watch_response::Body::Snapshot(ProtoWorld {
                tick: snap.tick,
                active_entity: snap.active_entity,
                entity_count: snap.entity_count as u32,
                width: snap.width as u32,
                height: snap.height as u32,
                winner: snap.winner,
                entities: snapshot_to_proto_entities(&snap),
            })),
        };

        let mut rx = self
            .actor
            .ask(Subscribe)
            .into_future()
            .instrument(tracing::info_span!("world.watch"))
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;

        obs::metrics().watch_streams.add(1, &[]);

        let (tx, rx_out) = mpsc::channel(256);
        let _ = tx.send(Ok(snapshot_msg)).await;

        // Bridge broadcast::Receiver<(tick, Event)> → mpsc::Sender.
        tokio::spawn(async move {
            while let Ok((tick, event)) = rx.recv().await {
                let proto_event = convert_event(&event, tick);
                let msg = WatchResponse {
                    body: Some(crate::world::watch_response::Body::Event(proto_event)),
                };
                if tx.send(Ok(msg)).await.is_err() {
                    break;
                }
            }
        });

        Ok(Response::new(Box::pin(ReceiverStream::new(rx_out))))
    }
}
