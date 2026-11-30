//! Server bootstrap: build the `WorldService` + `LobbyService` and wrap both
//! in the OIDC interceptor (ADR-006).

use std::sync::Arc;

use tonic::service::interceptor::{InterceptedService, Interceptor};
use tonic::{Request, Status};

use crate::WorldServiceImpl;
use crate::ai::spawn_ai_driver;
use crate::auth::Auth;
use crate::lobby;
use crate::overworld;
use crate::world::battle_service_server::BattleServiceServer;
use crate::world::lobby_service_server::LobbyServiceServer;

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
    pub overworld: InterceptedService<overworld::OverworldServiceServerWrap, AuthInterceptor>,
}

/// Build the battle + lobby + overworld services, arm the AI driver for the
/// non-player faction, and wrap all in the OIDC interceptor. Mutations and
/// Subscribe require a bearer token when `SSO_ISSUER_URL` is configured; dev
/// mode passes everything through. The lobby service shares the authoritative
/// actor so `SelectCharacter` can bind entities to a session subject
/// (issues #15/#20). The overworld service is sim-free (#78/#83).
pub async fn serve() -> Result<ServePair, String> {
    let service = WorldServiceImpl::new().await;
    build_pair(service).await
}

/// Assemble the gRPC service pair around a CALLER-OWNED `WorldServiceImpl`
/// (test seam: lets an integration test drive one shared instance and inspect
/// its progression store after resolution).
pub async fn build_pair(service: WorldServiceImpl) -> Result<ServePair, String> {
    // AI plays the non-player faction on the same authoritative actor.
    spawn_ai_driver(service.actor.clone(), service.epoch.clone());
    // OIDC gate (ADR-006): Apply/Watch/Reset require a bearer token when
    // SSO_ISSUER_URL is configured; dev mode passes everything through.
    let auth_mw = Auth::from_env().await.map_err(|e| {
        tracing::error!(error = %e, "auth init failed (SSO_FAIL_CLOSED)");
        e
    })?;
    // #211: transport guard (concurrency cap + token-bucket rate) shared by
    // every service; sheds with ResourceExhausted when exceeded.
    let guard = crate::transport::TransportGuard::from_env();
    let interceptor = AuthInterceptor {
        inner: Arc::new(move |req| {
            let _slot = guard.acquire()?;
            auth_mw.interceptor()(req)
        }),
    };
    service.spawn_progression_watcher();
    let lobby_actor = service.actor.clone();
    let progression = service.progression.clone();
    let sheets = service.sheets.clone();
    // #211: explicit message-size bounds on every generated server, applied
    // BEFORE interceptor wrapping (InterceptedService does not re-expose them).
    let (decode, encode) = crate::transport::MESSAGE_SIZE_BOUNDS;
    let world = tonic::service::interceptor::InterceptedService::new(
        BattleServiceServer::new(service)
            .max_decoding_message_size(decode)
            .max_encoding_message_size(encode),
        interceptor.clone(),
    );
    let mut lobby_svc = lobby::build(lobby_actor);
    lobby_svc.progression = Some(progression);
    lobby_svc.sheets = Some(sheets);
    // Exploration: one shared positions map between overworld (travel) and
    // lobby (battle seeding from the current zone's encounter).
    let positions: std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<String, String>>,
    > = Default::default();
    lobby_svc.positions = Some(positions.clone());
    let lobby = tonic::service::interceptor::InterceptedService::new(
        LobbyServiceServer::new(lobby_svc)
            .max_decoding_message_size(decode)
            .max_encoding_message_size(encode),
        interceptor.clone(),
    );
    let overworld = overworld::build_bounded(
        overworld::OverworldServiceImpl::with_shared_positions(positions),
        interceptor,
        decode,
        encode,
    );
    Ok(ServePair {
        world,
        lobby,
        overworld,
    })
}

/// Bind all services on an OS-assigned ephemeral port and return the bound
/// address. Used by real-gRPC integration tests (e.g. hakurei-agent's #110
/// regression: a live campaign must resolve through the Subscribe bridge).
pub async fn serve_ephemeral() -> Result<(std::net::SocketAddr, tokio::task::JoinHandle<()>), String>
{
    let pair = serve().await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind failed: {e}"))?;
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        if let Err(e) = tonic::transport::Server::builder()
            .add_service(pair.world)
            .add_service(pair.lobby)
            .add_service(pair.overworld)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
        {
            tracing::error!(error = %e, "test server exited");
        }
    });
    Ok((addr, handle))
}
