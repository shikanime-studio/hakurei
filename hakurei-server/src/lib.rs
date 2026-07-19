use hakurei_world::{Command as SimCommand, Event as SimEvent, World as SimWorld, step};

pub mod world {
    tonic::include_proto!("world");
}

use async_trait::async_trait;
use tonic::{Request, Response, Status};
use world::world_service_server::{WorldService, WorldServiceServer};
use world::{Event, Rejected, StepRequest, StepResponse, Stepped, World, event};

#[derive(Default)]
pub struct WorldServiceImpl;

#[async_trait]
impl WorldService for WorldServiceImpl {
    async fn step(&self, request: Request<StepRequest>) -> Result<Response<StepResponse>, Status> {
        let req = request.into_inner();
        let state = SimWorld {
            tick: req.state.map(|w| w.tick).unwrap_or_default(),
        };
        // ponytail: only Noop exists (#2); illegal commands land in #3/#4.
        let cmd = match req.command.and_then(|c| c.kind) {
            Some(world::command::Kind::Noop(_)) | None => SimCommand::Noop,
        };
        let (next, events) = step(&state, &cmd);
        let events = events
            .into_iter()
            .map(|e| Event {
                kind: Some(match e {
                    SimEvent::Rejected => event::Kind::Rejected(Rejected {}),
                    SimEvent::Stepped => event::Kind::Stepped(Stepped {}),
                }),
            })
            .collect();
        Ok(Response::new(StepResponse {
            state: Some(World { tick: next.tick }),
            events,
        }))
    }
}

pub fn serve() -> WorldServiceServer<WorldServiceImpl> {
    WorldServiceServer::new(WorldServiceImpl::default())
}
