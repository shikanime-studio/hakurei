//! Server bootstrap: build the `WorldService` + `LobbyService` and wrap both
//! in the OIDC interceptor (ADR-006).

use std::sync::Arc;

use tonic::service::interceptor::{InterceptedService, Interceptor};
use tonic::{Request, Status};

use crate::ai::spawn_ai_driver;
use crate::auth::Auth;
use crate::lobby;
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

/// Both gRPC services, each wrapped in the shared OIDC interceptor.
pub struct ServePair {
    pub world: InterceptedService<BattleServiceServer<WorldServiceImpl>, AuthInterceptor>,
    pub lobby: InterceptedService<LobbyServiceServer<lobby::LobbyServiceImpl>, AuthInterceptor>,
}

/// Build the battle + lobby services, arm the AI driver for the non-player
/// faction, and wrap both in the OIDC interceptor. Mutations and Subscribe
/// require a bearer token when `SSO_ISSUER_URL` is configured; dev mode passes
/// everything through. The lobby service shares the authoritative actor so
/// `SelectCharacter` can bind entities to a session subject (issues #15/#20).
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
    // A2A gateway (#45/#59): same authoritative actor, separate HTTP surface.
    let a2a_addr: std::net::SocketAddr = std::env::var("HAKUREI_A2A_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:9901".into())
        .parse()
        .map_err(|e| format!("HAKUREI_A2A_ADDR invalid: {e}"))?;
    {
        let a2a_actor = service.actor.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::a2a::serve_a2a(a2a_actor, a2a_addr).await {
                tracing::error!(error = %e, %a2a_addr, "a2a gateway failed");
            }
        });
    }
    tracing::info!(%a2a_addr, "a2a gateway listening");
    let world = BattleServiceServer::with_interceptor(service, interceptor.clone());
    let lobby = LobbyServiceServer::with_interceptor(lobby::build(lobby_actor), interceptor);
    Ok(ServePair { world, lobby })
}
