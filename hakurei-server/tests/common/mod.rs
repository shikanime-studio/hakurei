//! Shared by the integration tests: a server in this process, and requests
//! that carry a subject the way the auth interceptor would add it.
#![allow(dead_code)]

pub mod process;

use std::time::Duration;

use hakurei_content::{ZONE_SHRINE, find_place, find_zone};
use hakurei_server::ServerState;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::{
    Coord, GetStateRequest, Location, SelectCharacterRequest, TravelRequest, WalkRequest, World,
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

pub async fn travel(server: &ServerState, subject: &str, zone: &str) -> Result<Location, Status> {
    let target_zone = zone.into();
    let travel = req(subject, TravelRequest { target_zone });
    let there = server.overworld_service().travel(travel).await?;
    Ok(there.into_inner())
}

/// Bring a player to a place, zone by zone.
pub async fn walk_to(server: &ServerState, subject: &str, place: &str) {
    let (goal, place) = find_place(place).expect("the place exists");
    let here = server.locations.load(subject).await.unwrap().spot.zone.id;
    let mut routes = vec![vec![here]];
    let mut next = 0;
    while *routes[next].last().unwrap() != goal.id {
        let route = routes[next].clone();
        for link in find_zone(route.last().unwrap()).unwrap().links {
            if !route.contains(link) {
                routes.push([route.as_slice(), &[link]].concat());
            }
        }
        next += 1;
    }
    for zone in &routes[next][1..] {
        travel(server, subject, zone).await.expect("a linked zone");
    }
    let (x, y) = place.pos;
    let beside = (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| hakurei_core::world::Coord::new(x + dx, y + dy)))
        .find(|cell| goal.walkable(*cell))
        .expect("open ground beside the place");
    let there = walk(server, subject, (beside.x, beside.y)).await.unwrap();
    assert_eq!(there.place_id, place.id);
}

/// A subject no other test or earlier run has used.
pub fn player(name: &str) -> String {
    format!("{name}-{}", rand::random::<u32>())
}
