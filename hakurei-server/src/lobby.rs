//! LobbyService: identity-aware session + roster RPCs (issue #20).
//!
//! Complements the ownership registry (#15): `GetSession` surfaces the
//! caller's verified subject, `ListCharacters` drives the client roster from
//! the server (instead of a hardcoded client list), and `SelectCharacter`
//! binds the caller's subject to a player entity so `Apply` can be authorized
//! per-owner.

use kameo::actor::ActorRef;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::world::lobby_service_server::{LobbyService, LobbyServiceServer};
use crate::world::{
    CharacterInfo, GetSessionRequest, GetSessionResponse, ListCharactersRequest,
    ListCharactersResponse, SelectCharacterRequest, SelectCharacterResponse,
};
use hakurei_core::world::actor::{SetOwner, Snapshot, WorldActor};
use hakurei_core::world::ownership::Owner;
use hakurei_core::world::{REIMU, MARISA};

/// The playable roster the server advertises. Youkai Mountain is the AI
/// faction, so its characters are not offered to players.
const ROSTER: &[(u32, &str)] = &[(REIMU, "Reimu"), (MARISA, "Marisa")];

#[derive(Clone)]
pub struct LobbyServiceImpl {
    pub actor: ActorRef<WorldActor>,
}

#[async_trait::async_trait]
impl LobbyService for LobbyServiceImpl {
    async fn get_session(
        &self,
        request: Request<GetSessionRequest>,
    ) -> Result<Response<GetSessionResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let display_name = subject.clone();
        Ok(Response::new(GetSessionResponse {
            subject,
            display_name,
        }))
    }

    async fn list_characters(
        &self,
        _request: Request<ListCharactersRequest>,
    ) -> Result<Response<ListCharactersResponse>, Status> {
        let characters = ROSTER
            .iter()
            .map(|(class, name)| CharacterInfo {
                class: *class,
                name: name.to_string(),
            })
            .collect();
        Ok(Response::new(ListCharactersResponse { characters }))
    }

    async fn select_character(
        &self,
        request: Request<SelectCharacterRequest>,
    ) -> Result<Response<SelectCharacterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let req = request.into_inner();
        // Find a player entity of the requested class and bind it to the
        // caller. Re-selecting rebinds (last writer wins) — fine for a demo,
        // and exactly the multiplayer hand-off the registry enables (#15).
        let snap = self
            .actor
            .ask(Snapshot)
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        let entity = snap
            .entities
            .iter()
            .find(|e| e.class == req.class)
            .map(|e| e.id)
            .ok_or_else(|| {
                Status::not_found(format!("no character of class {}", req.class))
            })?;
        self.actor
            .ask(SetOwner {
                entity,
                owner: Owner::Subject(subject),
            })
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        Ok(Response::new(SelectCharacterResponse { entity }))
    }
}

/// Build the lobby service, sharing the authoritative actor with the world
/// service.
pub fn build(actor: ActorRef<WorldActor>) -> LobbyServiceImpl {
    LobbyServiceImpl { actor }
}
