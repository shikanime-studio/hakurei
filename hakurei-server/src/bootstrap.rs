//! Server bootstrap: build the `WorldService` + `LobbyService` and wrap both
//! in the OIDC interceptor (ADR-006).

use std::sync::Arc;

use tonic::service::interceptor::{InterceptedService, Interceptor};
use tonic::{Request, Status};

use crate::ai::spawn_ai_driver;
use crate::auth::Auth;
use crate::lobby;
use crate::overworld;
use crate::world::lobby_service_server::LobbyServiceServer;
use crate::world::battle_service_server::BattleServiceServer;
use crate::WorldServiceImpl;

/// Concrete interceptor type so the served services can be stored in a struct
/// (a bare `impl Trait` closure is not a valid field type).
#[derive(Clone)]
pub struct AuthInterceptor {
    inner: Arc<dyn Fn(Request<()>) -> Result<Request<()>, Status> + Send + Sync>,
}

impl Interceptor for AuthInterceptor {
    fn call(&mut self, req: Request<()>) -> Result<Request<()>, Status> {
        (self.inner)(req)
    }
}

/// All gRPC services, each wrapped in the shared OIDC interceptor.
pub struct ServePair {
    pub world: InterceptedService<BattleServiceServer<WorldServiceImpl>, AuthInterceptor>,
    pub lobby: InterceptedService<LobbyServiceServer<lobby::LobbyServiceImpl>, AuthInterceptor>,
    pub overworld:
        InterceptedService<overworld::OverworldServiceServerWrap, AuthInterceptor>,
}

/// Build the battle + lobby + overworld services, arm the AI driver for the
/// non-player faction, and wrap all in the OIDC interceptor. Mutations and
/// Subscribe require a bearer token when `SSO_ISSUER_URL` is configured; dev
/// mode passes everything through. The lobby service shares the authoritative
/// actor so `SelectCharacter` can bind entities to a session subject
/// (issues #15/#20). The overworld service is sim-free (#78/#83).
pub async fn serve() -> Result<ServePair, String> {
    let service = WorldServiceImpl::new().await;
    // AI plays the non-player faction on the same authoritative actor.
    spawn_ai_driver(service.actor.clone(), service.epoch.clone());
    // OIDC gate (ADR-006): Apply/Watch/Reset require a bearer token when
    // SSO_ISSUER_URL is configured; dev mode passes everything through.
    let auth_mw = Auth::from_env()
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "auth init failed (SSO_FAIL_CLOSED)");
            e
        })?;
    let interceptor = AuthInterceptor {
        inner: Arc::new(move |req| auth_mw.interceptor()(req)),
    };
    let lobby_actor = service.actor.clone();
    let world = BattleServiceServer::with_interceptor(service, interceptor.clone());
    let lobby = LobbyServiceServer::with_interceptor(lobby::build(lobby_actor), interceptor.clone());
    let overworld = overworld::build(overworld::OverworldServiceImpl::new(), interceptor);
    Ok(ServePair { world, lobby, overworld })
}
