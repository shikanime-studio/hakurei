use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::Stream;
use hakurei_core::world::actor::{
    Apply, NoCheckpoint, Reset, Snapshot, Subscribe, WorldActor, WorldSnapshot,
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

pub mod auth;
pub mod obs;
pub mod persistence;
use persistence::Persistence;

pub mod world {
    tonic::include_proto!("world");
}

use async_trait::async_trait;
use tonic::service::interceptor::InterceptedService;
use world::world_service_server::{WorldService, WorldServiceServer};
use world::{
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
    actor: ActorRef<WorldActor>,
    epoch: Arc<AtomicU64>,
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
        let epoch = Arc::new(AtomicU64::new(0));
        Self { actor, epoch }
    }
}

/// Rebuild a `World` from a deserialized `WorldSnapshot`.
fn rebuild_world_from_snapshot(snap: WorldSnapshot) -> World {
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
fn seed_world() -> World {
    let mut world = World::new(10, 10);
    world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    world.spawn_entity(1, MARISA, FACTION_FOREST, Coord::new(1, 1));
    world.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(8, 8));
    world.spawn_entity(3, CIRNO, FACTION_MOUNTAIN, Coord::new(7, 9));
    world
}

/// Whether an entity of this faction is driven by the server-side AI rather
/// than a human client.
/// ponytail: single-player demo — all Mountain entities are AI. Replace with
/// per-entity ownership (session → entity) when the client grows accounts.
fn ai_controlled(faction: u32) -> bool {
    faction == FACTION_MOUNTAIN
}

/// Spawn a background driver that plays AI-controlled entities.
///
/// Subscribes to the actor's event broadcast; whenever an AI entity's turn
/// starts, it pauses briefly (so the human sees the turn change), then asks
/// the pure `ai::decide` policy for a command and applies it through the same
/// `Apply` seam as a human client.
pub fn spawn_ai_driver(actor: ActorRef<WorldActor>, epoch: Arc<AtomicU64>) {
    // Capture our generation before spawning; a Reset bumps the epoch so any
    // older driver stops itself on its next turn check (issue #12).
    let generation = epoch.fetch_add(1, Ordering::SeqCst);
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
        while let Ok(event) = rx.recv().await {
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
                    let Some(e) = snap.entities.iter().find(|e| e.id == entity) else {
                        continue;
                    };
                    if !ai_controlled(e.faction) {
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

/// Convert a core `WorldSnapshot` → proto entities.
fn snapshot_to_proto_entities(snap: &WorldSnapshot) -> Vec<EntityState> {
    snap.entities
        .iter()
        .map(|e| EntityState {
            id: e.id,
            class: e.class,
            faction: e.faction,
            pos: Some(world::Coord { x: e.x, y: e.y }),
            hp: e.hp,
            max_hp: e.max_hp,
            ap: e.ap,
            mp: e.mp,
            alive: e.alive,
        })
        .collect()
}

fn convert_event(event: &Event) -> world::Event {
    use world::event::Kind;
    let kind = match event {
        Event::Stepped => Kind::Stepped(world::Stepped {}),
        Event::Rejected => Kind::Rejected(world::Rejected {}),
        Event::Damage { target, amount } => Kind::Damage(world::Damage {
            target: *target,
            amount: *amount,
        }),
        Event::Moved {
            actor,
            from,
            to,
            mp_cost,
        } => Kind::Moved(world::Moved {
            actor: *actor,
            from: Some(world::Coord {
                x: from.x,
                y: from.y,
            }),
            to: Some(world::Coord { x: to.x, y: to.y }),
            mp_cost: *mp_cost,
        }),
        Event::SpellCast {
            caster,
            card,
            target,
            ap_cost,
        } => Kind::SpellCast(world::SpellCast {
            caster: *caster,
            card: *card,
            target: Some(world::Coord {
                x: target.x,
                y: target.y,
            }),
            ap_cost: *ap_cost,
        }),
        Event::StatusApplied { target, status } => Kind::StatusApplied(world::StatusApplied {
            target: *target,
            status: match status {
                hakurei_core::world::StatusKind::Frozen => world::StatusKind::Frozen as i32,
            },
        }),
        Event::StatusEnded { target, status } => Kind::StatusEnded(world::StatusEnded {
            target: *target,
            status: match status {
                hakurei_core::world::StatusKind::Frozen => world::StatusKind::Frozen as i32,
            },
        }),
        Event::Died { entity } => Kind::Died(world::Died { entity: *entity }),
        Event::TurnEnded { next_entity } => Kind::TurnEnded(world::TurnEnded {
            next_entity: *next_entity,
        }),
        Event::TurnStarted { entity, ap, mp } => Kind::TurnStarted(world::TurnStarted {
            entity: *entity,
            ap: *ap,
            mp: *mp,
        }),
        Event::BattleEnded { winner } => Kind::BattleEnded(world::BattleEnded { winner: *winner }),
    };
    world::Event { kind: Some(kind) }
}

fn convert_command(cmd: &world::Command) -> Result<Command, Status> {
    use world::command::Kind;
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
        auth::require_subject(&request)?;
        let req = request.into_inner();
        let proto_cmd = req
            .command
            .ok_or_else(|| Status::invalid_argument("command missing"))?;
        let command = convert_command(&proto_cmd)?;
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
        let proto_events = events.iter().map(convert_event).collect();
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
        self.epoch.fetch_add(1, Ordering::SeqCst);
        spawn_ai_driver(self.actor.clone(), self.epoch.clone());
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
            body: Some(world::watch_response::Body::Snapshot(ProtoWorld {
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

        // Bridge broadcast::Receiver → mpsc::Sender.
        tokio::spawn(async move {
            while let Ok(event) = rx.recv().await {
                let proto_event = convert_event(&event);
                let msg = WatchResponse {
                    body: Some(world::watch_response::Body::Event(proto_event)),
                };
                if tx.send(Ok(msg)).await.is_err() {
                    break;
                }
            }
        });

        Ok(Response::new(Box::pin(ReceiverStream::new(rx_out))))
    }
}

pub async fn serve() -> InterceptedService<
    WorldServiceServer<WorldServiceImpl>,
    impl FnMut(Request<()>) -> Result<Request<()>, Status> + Send + Clone + 'static + use<>,
> {
    let service = WorldServiceImpl::new().await;
    // AI plays the non-player faction on the same authoritative actor.
    spawn_ai_driver(service.actor.clone(), service.epoch.clone());
    // OIDC gate (ADR-006): Apply/Watch/Reset require a bearer token when
    // SSO_ISSUER_URL is configured; dev mode passes everything through.
    let auth = auth::Auth::from_env().await;
    WorldServiceServer::with_interceptor(service, auth.interceptor())
}
