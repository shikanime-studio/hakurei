use hakurei_sim::{Command as SimCommand, Event as SimEvent, World as SimWorld, step};

pub mod world_sim {
    tonic::include_proto!("world_sim");
}

use async_trait::async_trait;
use tonic::{Request, Response, Status};
use world_sim::world_sim_server::{WorldSim, WorldSimServer};
use world_sim::{Event, Rejected, StepRequest, StepResponse, Stepped, World, event};

#[derive(Default)]
pub struct WorldSimService;

#[async_trait]
impl WorldSim for WorldSimService {
    async fn step(&self, request: Request<StepRequest>) -> Result<Response<StepResponse>, Status> {
        let req = request.into_inner();
        let state = SimWorld {
            tick: req.state.map(|w| w.tick).unwrap_or_default(),
        };
        // ponytail: only Noop exists (#2); illegal commands land in #3/#4.
        let cmd = match req.command.and_then(|c| c.kind) {
            Some(world_sim::command::Kind::Noop(_)) | None => SimCommand::Noop,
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

pub fn serve() -> WorldSimServer<WorldSimService> {
    WorldSimServer::new(WorldSimService::default())
}
