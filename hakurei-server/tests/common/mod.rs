//! Shared by the integration tests: a server in this process, and requests
//! that carry a subject the way the auth interceptor would add it.
#![allow(dead_code)]

pub mod process;

use std::time::Duration;

use hakurei_server::ServerState;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::{GetStateRequest, SelectCharacterRequest, World};
use tonic::Request;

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

/// A subject no other test or earlier run has used.
pub fn player(name: &str) -> String {
    format!("{name}-{}", rand::random::<u32>())
}
