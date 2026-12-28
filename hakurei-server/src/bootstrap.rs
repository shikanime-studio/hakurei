//! Server bootstrap: open the stores, build the gRPC services and wrap them in
//! the OIDC interceptor (ADR-006).

use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::service::interceptor::{InterceptedService, Interceptor};
use tonic::transport::Server;
use tonic::{Request, Status};

use crate::accounts::AccountStore;
use crate::auth::Auth;
use crate::battle_service::BattleServiceImpl;
use crate::battle_store::BattleStore;
use crate::battles::Battles;
use crate::cluster::Cluster;
use crate::friends::FriendStore;
use crate::groups::GroupStore;
use crate::guilds::GuildStore;
use crate::lobby::LobbyServiceImpl;
use crate::locations::LocationStore;
use crate::overworld::OverworldServiceImpl;
use crate::post::Post;
use crate::sheet::SheetStore;
use crate::social::{Patience, SocialServiceImpl};
use crate::story::{StoryServiceImpl, StoryStore};
use crate::world::battle_service_server::BattleServiceServer;
use crate::world::lobby_service_server::LobbyServiceServer;
use crate::world::overworld_service_server::OverworldServiceServer;
use crate::world::social_service_server::SocialServiceServer;
use crate::world::story_service_server::StoryServiceServer;

/// Pause before the server plays a turn, unless `HAKUREI_AI_PACE_MS` is set.
const DEFAULT_AI_PACE: Duration = Duration::from_millis(600);

/// What the services share. Everything a player keeps is in the stores.
#[derive(Clone)]
pub struct ServerState {
    pub battles: Battles,
    pub cluster: Cluster,
    pub sheets: SheetStore,
    pub story: StoryStore,
    pub accounts: AccountStore,
    pub locations: LocationStore,
    pub groups: GroupStore,
    pub friends: FriendStore,
    pub guilds: GuildStore,
    pub post: Post,
    pub patience: Patience,
    pub practice_scenario: Option<String>,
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
        let pool = crate::db::connect().await?;
        let cluster = match (std::env::var("HAKUREI_NODE_URL"), &pool) {
            (Ok(url), Some(pool)) => Cluster::new(pool, &url)?,
            (Ok(_), None) => {
                tracing::warn!("HAKUREI_NODE_URL has no effect without DATABASE_URL");
                Cluster::alone()
            }
            (Err(_), _) => Cluster::alone(),
        };
        let mut state = Self::new(pool, ai_pace, cluster);
        if let Ok(scenario) = std::env::var("HAKUREI_SCENARIO") {
            state.practice_scenario = Some(scenario);
        }
        Ok(state)
    }

    /// Must run inside a Tokio runtime. Without a pool, nothing outlives the
    /// process.
    pub fn new(pool: Option<PgPool>, ai_pace: Duration, cluster: Cluster) -> Self {
        let sheets = SheetStore::new(pool.clone());
        let story = StoryStore::new(pool.clone());
        let locations = LocationStore::new(pool.clone());
        let store = BattleStore::new(
            pool.clone(),
            sheets.clone(),
            story.clone(),
            locations.clone(),
        );
        Self {
            battles: Battles::new(store, ai_pace, cluster.clone()),
            cluster,
            sheets,
            story,
            accounts: AccountStore::new(pool.clone()),
            locations,
            groups: GroupStore::new(pool.clone()),
            friends: FriendStore::new(pool.clone()),
            guilds: GuildStore::new(pool.clone()),
            post: Post::new(pool),
            patience: Patience::default(),
            practice_scenario: None,
        }
    }

    /// A server alone, without a database, where players can practise the
    /// skirmish anywhere.
    pub fn in_memory(ai_pace: Duration) -> Self {
        Self {
            practice_scenario: Some("skirmish".into()),
            ..Self::new(None, ai_pace, Cluster::alone())
        }
    }

    pub fn battle_service(&self) -> BattleServiceImpl {
        BattleServiceImpl {
            battles: self.battles.clone(),
            cluster: self.cluster.clone(),
            sheets: self.sheets.clone(),
        }
    }

    pub fn overworld_service(&self) -> OverworldServiceImpl {
        OverworldServiceImpl {
            locations: self.locations.clone(),
            accounts: self.accounts.clone(),
            battles: self.battles.clone(),
            cluster: self.cluster.clone(),
        }
    }

    pub fn lobby_service(&self) -> LobbyServiceImpl {
        LobbyServiceImpl {
            battles: self.battles.clone(),
            cluster: self.cluster.clone(),
            sheets: self.sheets.clone(),
            accounts: self.accounts.clone(),
            story: self.story.clone(),
            locations: self.locations.clone(),
            practice_scenario: self.practice_scenario.clone(),
            groups: self.groups.clone(),
            post: self.post.clone(),
        }
    }

    pub fn social_service(&self) -> SocialServiceImpl {
        SocialServiceImpl {
            accounts: self.accounts.clone(),
            locations: self.locations.clone(),
            sheets: self.sheets.clone(),
            groups: self.groups.clone(),
            friends: self.friends.clone(),
            guilds: self.guilds.clone(),
            battles: self.battles.clone(),
            post: self.post.clone(),
            cluster: self.cluster.clone(),
            patience: self.patience.clone(),
        }
    }

    pub fn story_service(&self) -> StoryServiceImpl {
        StoryServiceImpl {
            story: self.story.clone(),
            locations: self.locations.clone(),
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
    pub social: Guarded<SocialServiceServer<SocialServiceImpl>>,
    pub story: Guarded<StoryServiceServer<StoryServiceImpl>>,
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
            OverworldServiceServer::new(state.overworld_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            interceptor.clone(),
        ),
        social: InterceptedService::new(
            SocialServiceServer::new(state.social_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            interceptor.clone(),
        ),
        story: InterceptedService::new(
            StoryServiceServer::new(state.story_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            interceptor,
        ),
    })
}

/// How long open requests may take to finish once the server stops.
const DRAIN_FOR: Duration = Duration::from_secs(10);

/// Serve `state` on `listener` until `stop` resolves. Then hand the battles to
/// the other servers, and finish what is still open.
pub async fn serve(
    state: &ServerState,
    server: Server,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
) -> Result<(), String> {
    let services = services(state).await?;
    let serving = server
        // Ends the streams of clients that vanished.
        .http2_keepalive_interval(Some(Duration::from_secs(30)))
        .add_service(services.battle)
        .add_service(services.lobby)
        .add_service(services.overworld)
        .add_service(services.social)
        .add_service(services.story)
        .serve_with_incoming_shutdown(TcpListenerStream::new(listener), state.cluster.stopped());
    let mut serving = pin!(serving);
    // The listener already accepts, so requests from other servers just wait.
    state.cluster.join().await?;
    tokio::select! {
        ended = &mut serving => return ended.map_err(|e| e.to_string()),
        () = stop => {}
    }
    tracing::info!("stopping");
    // Keep answering while the others take over.
    let leave = async {
        state.cluster.leave().await;
        tokio::time::sleep(DRAIN_FOR).await;
    };
    tokio::select! {
        ended = serving => ended.map_err(|e| e.to_string()),
        () = leave => Ok(()),
    }
}

/// Serve `state` on a free local port, for tests that need a real server.
/// Returns its address and the task that runs it.
pub async fn serve_ephemeral(
    state: &ServerState,
) -> Result<(SocketAddr, tokio::task::JoinHandle<()>), String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind failed: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let state = state.clone();
    let handle = tokio::spawn(async move {
        let never = std::future::pending();
        if let Err(e) = serve(&state, Server::builder(), listener, never).await {
            tracing::error!(error = %e, "test server exited");
        }
    });
    Ok((addr, handle))
}
