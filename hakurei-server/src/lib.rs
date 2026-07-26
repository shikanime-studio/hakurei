use std::pin::Pin;

use futures::Stream;
use hakurei_core::world::actor::{Apply, Snapshot, Subscribe, WorldActor};
use hakurei_core::world::{CIRNO, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU};
use hakurei_core::world::{Command, Coord, Event, World};
use kameo::actor::{ActorRef, Spawn};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Response, Status};

pub mod world {
    tonic::include_proto!("world");
}

use async_trait::async_trait;
use world::world_service_server::{WorldService, WorldServiceServer};
use world::{
    ApplyRequest, ApplyResponse, EntityState, KeepaliveRequest, KeepaliveResponse, WatchRequest,
    WatchResponse, World as ProtoWorld,
};

/// The world service wraps the combat `WorldActor` (ADR-003), not the presence
/// tree. It holds one `ActorRef<WorldActor>` — the single authoritative sim
/// (ADR-001) — and routes gRPC calls to `ask(Apply)` / `ask(Snapshot)`.
#[derive(Clone)]
pub struct WorldServiceImpl {
    actor: ActorRef<WorldActor>,
}

impl WorldServiceImpl {
    pub async fn new() -> Self {
        // Spawn the single authoritative world with two demo combatants.
        let mut world = World::new(10, 10);
        world.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
        world.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
        let actor = WorldActor::spawn(world);
        Self { actor }
    }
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
        Event::Moved { actor, from, to } => Kind::Moved(world::Moved {
            actor: *actor,
            from: Some(world::Coord {
                x: from.x,
                y: from.y,
            }),
            to: Some(world::Coord { x: to.x, y: to.y }),
        }),
        Event::SpellCast {
            caster,
            card,
            target,
        } => Kind::SpellCast(world::SpellCast {
            caster: *caster,
            card: *card,
            target: Some(world::Coord {
                x: target.x,
                y: target.y,
            }),
        }),
        Event::StatusApplied { target, status } => Kind::StatusApplied(world::StatusApplied {
            target: *target,
            status: format!("{:?}", status),
        }),
        Event::TurnEnded { next_entity } => Kind::TurnEnded(world::TurnEnded {
            next_entity: *next_entity,
        }),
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
        let req = request.into_inner();
        let proto_cmd = req
            .command
            .ok_or_else(|| Status::invalid_argument("command missing"))?;
        let command = convert_command(&proto_cmd)?;

        let events: Vec<Event> = self
            .actor
            .ask(Apply { command })
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;

        let proto_events = events.iter().map(convert_event).collect();
        Ok(Response::new(ApplyResponse {
            events: proto_events,
        }))
    }

    type WatchStream = Pin<Box<dyn Stream<Item = Result<WatchResponse, Status>> + Send>>;

    async fn watch(
        &self,
        _request: Request<WatchRequest>,
    ) -> Result<Response<Self::WatchStream>, Status> {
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
                entities: snap
                    .entities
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
                    })
                    .collect(),
            })),
        };

        let mut rx = self
            .actor
            .ask(Subscribe)
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;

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

pub async fn serve() -> WorldServiceServer<WorldServiceImpl> {
    WorldServiceServer::new(WorldServiceImpl::new().await)
}
