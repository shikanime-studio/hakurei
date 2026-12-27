//! Server bootstrap: open the stores, build the gRPC services and wrap them in
//! the OIDC interceptor (ADR-006).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tonic::service::interceptor::{InterceptedService, Interceptor};
use tonic::{Request, Status};

use crate::accounts::AccountStore;
use crate::auth::Auth;
use crate::battle_service::BattleServiceImpl;
use crate::battle_store::BattleStore;
use crate::battles::Battles;
use crate::lobby::LobbyServiceImpl;
use crate::overworld::OverworldServiceImpl;
use crate::sheet::SheetStore;
use crate::world::battle_service_server::BattleServiceServer;
use crate::world::lobby_service_server::LobbyServiceServer;
use crate::world::overworld_service_server::OverworldServiceServer;

/// Pause before the server plays a turn, unless `HAKUREI_AI_PACE_MS` is set.
const DEFAULT_AI_PACE: Duration = Duration::from_millis(600);

/// What the services share. Everything a player keeps is in the stores.
#[derive(Clone)]
pub struct ServerState {
    pub battles: Battles,
    pub sheets: SheetStore,
    pub accounts: AccountStore,
    pub overworld: OverworldServiceImpl,
    pub default_scenario: String,
}

impl ServerState {
    /// Read the environment and connect to the database, if there is one.
    pub async fn from_env() -> Result<Self, String> {
        let ai_pace = match std::env::var("HAKUREI_AI_PACE_MS") {
            Ok(ms) => Duration::from_millis(
                ms.parse()
                    .map_err(|e| format!("HAKUREI_AI_PACE_MS={ms}: {e}"))?,
            ),
            Err(_) => DEFAULT_AI_PACE,
        };
        let mut state = Self::new(crate::db::connect().await?, ai_pace);
        if let Ok(scenario) = std::env::var("HAKUREI_SCENARIO") {
            state.default_scenario = scenario;
        }
        Ok(state)
    }

    /// Must run inside a Tokio runtime. Without a pool, nothing outlives the
    /// process.
    pub fn new(pool: Option<PgPool>, ai_pace: Duration) -> Self {
        let sheets = SheetStore::new(pool.clone());
        let store = BattleStore::new(pool.clone(), sheets.clone());
        Self {
            battles: Battles::new(store, ai_pace),
            sheets,
            accounts: AccountStore::new(pool),
            overworld: OverworldServiceImpl::new(),
            default_scenario: "skirmish".into(),
        }
    }

    pub fn battle_service(&self) -> BattleServiceImpl {
        BattleServiceImpl {
            battles: self.battles.clone(),
            sheets: self.sheets.clone(),
        }
    }

    pub fn lobby_service(&self) -> LobbyServiceImpl {
        LobbyServiceImpl {
            battles: self.battles.clone(),
            sheets: self.sheets.clone(),
            accounts: self.accounts.clone(),
            overworld: self.overworld.clone(),
            default_scenario: self.default_scenario.clone(),
        }
    }
}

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

type Guarded<S> = InterceptedService<S, AuthInterceptor>;

/// All gRPC services, each wrapped in the shared OIDC interceptor.
pub struct Services {
    pub battle: Guarded<BattleServiceServer<BattleServiceImpl>>,
    pub lobby: Guarded<LobbyServiceServer<LobbyServiceImpl>>,
    pub overworld: Guarded<OverworldServiceServer<OverworldServiceImpl>>,
}

/// Build the services from the environment.
pub async fn serve() -> Result<Services, String> {
    services(&ServerState::from_env().await?).await
}

/// Build the services over `state`. They require a bearer token when
/// `SSO_ISSUER_URL` is configured; dev mode passes everything through.
pub async fn services(state: &ServerState) -> Result<Services, String> {
    let auth = Auth::from_env().await.inspect_err(|e| {
        tracing::error!(error = %e, "auth init failed (SSO_FAIL_CLOSED)");
    })?;
    // #211: transport guard (concurrency cap + token-bucket rate) shared by
    // every service; sheds with ResourceExhausted when exceeded.
    let guard = crate::transport::TransportGuard::from_env();
    let interceptor = AuthInterceptor {
        inner: Arc::new(move |req| {
            let _slot = guard.acquire()?;
            auth.interceptor()(req)
        }),
    };
    // #211: message-size bounds go on before the interceptor wraps the server,
    // because the wrapper does not expose them.
    let (decode, encode) = crate::transport::MESSAGE_SIZE_BOUNDS;
    Ok(Services {
        battle: InterceptedService::new(
            BattleServiceServer::new(state.battle_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            interceptor.clone(),
        ),
        lobby: InterceptedService::new(
            LobbyServiceServer::new(state.lobby_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            interceptor.clone(),
        ),
        overworld: InterceptedService::new(
            OverworldServiceServer::new(state.overworld.clone())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            interceptor,
        ),
    })
}

/// Serve `state` on a free local port, for tests that need a real server.
/// Returns its address and the task that runs it.
pub async fn serve_ephemeral(
    state: &ServerState,
) -> Result<(SocketAddr, tokio::task::JoinHandle<()>), String> {
    let services = services(state).await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind failed: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let handle = tokio::spawn(async move {
        if let Err(e) = tonic::transport::Server::builder()
            .add_service(services.battle)
            .add_service(services.lobby)
            .add_service(services.overworld)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
        {
            tracing::error!(error = %e, "test server exited");
        }
    });
    Ok((addr, handle))
}
