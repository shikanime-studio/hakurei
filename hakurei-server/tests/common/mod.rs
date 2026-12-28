//! Shared by the integration tests: a server in this process, and requests
//! that carry a subject the way the auth interceptor would add it.
#![allow(dead_code)]

pub mod games;
pub mod process;
pub mod proxy;

use std::time::Duration;

use hakurei_content::{find_place, land};
use hakurei_server::ServerState;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::{
    Coord, GetLocationRequest, GetStateRequest, Location, SelectCharacterRequest, WalkRequest,
    World,
};
use tonic::{Request, Status};

pub const REIMU: u32 = hakurei_core::world::REIMU;
pub const MARISA: u32 = hakurei_core::world::MARISA;

/// A server without a database whose enemies act at once.
pub fn server() -> ServerState {
    ServerState::in_memory(Duration::ZERO)
}

pub fn req<T>(subject: &str, message: T) -> Request<T> {
    let mut request = Request::new(message);
    request.extensions_mut().insert(subject.to_string());
    request
}

/// Start a private battle as `class`. Returns its id.
pub async fn start(server: &ServerState, subject: &str, class: u32) -> u64 {
    let request = SelectCharacterRequest {
        class,
        ..Default::default()
    };
    server
        .lobby_service()
        .select_character(req(subject, request))
        .await
        .expect("battle starts")
        .into_inner()
        .battle_id
}

pub async fn state(server: &ServerState, battle_id: u64) -> World {
    server
        .battle_service()
        .get_state(req("watcher", GetStateRequest { battle_id }))
        .await
        .expect("get_state")
        .into_inner()
}

pub async fn walk(
    server: &ServerState,
    subject: &str,
    target: (i32, i32),
) -> Result<Location, Status> {
    let (x, y) = target;
    let target = Some(Coord { x, y });
    let walk = req(subject, WalkRequest { target });
    let there = server.overworld_service().walk(walk).await?;
    Ok(there.into_inner())
}

/// Bring a player next to a place, from wherever they are.
pub async fn walk_to(server: &ServerState, subject: &str, place: &str) {
    let (zone, place) = find_place(place).expect("the place exists");
    let request = req(subject, GetLocationRequest {});
    let here = server.overworld_service().get_location(request).await;
    let here = here.unwrap().into_inner().cell.unwrap();
    let here = hakurei_core::world::Coord::new(here.x, here.y);
    let (x, y) = place.pos;
    let way = (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| zone.cell((x + dx, y + dy))))
        .filter_map(|beside| land().path(here, beside, 1000))
        .min_by_key(Vec::len)
        .expect("a way to the place");
    let parts = way.chunks(40).filter_map(|part| part.last());
    for part in parts {
        walk(server, subject, (part.x, part.y)).await.unwrap();
    }
    let request = req(subject, GetLocationRequest {});
    let there = server.overworld_service().get_location(request).await;
    assert_eq!(there.unwrap().into_inner().place_id, place.id);
}

/// A subject no other test or earlier run has used.
pub fn player(name: &str) -> String {
    format!("{name}-{}", rand::random::<u32>())
}
