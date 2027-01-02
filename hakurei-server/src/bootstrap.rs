//! Server bootstrap: open the stores, build the gRPC services and wrap them in
//! the OIDC interceptor (ADR-006).

use std::net::SocketAddr;
use std::time::Duration;

use hakurei_gameserver::flags::Flags;
use hakurei_gameserver::pg::Pool;
use hakurei_gameserver::serve::Gate;
use hakurei_gameserver::status::NODE_URL;
use hakurei_gameserver::transport::{
    DEFAULT_MAX_CONCURRENT, DEFAULT_RATE_PER_SEC, MESSAGE_SIZE_BOUNDS, TransportGuard,
};
use hakurei_script_host::Scripts;
use tokio::net::TcpListener;
use tonic::service::Routes;
use tonic::service::interceptor::InterceptedService;
use tonic::transport::Server;

use crate::accounts::AccountStore;
use crate::auth::Auth;
use crate::bags::BagStore;
use crate::battle_service::BattleServiceImpl;
use crate::battles::{BattleRules, Battles};
use crate::cluster::Cluster;
use crate::contest_service::ContestServiceImpl;
use crate::contests::ContestStore;
use crate::errand_service::ErrandServiceImpl;
use crate::errands::ErrandStore;
use crate::features::{FeatureServiceImpl, Features};
use crate::friends::FriendStore;
use crate::groups::GroupStore;
use crate::guilds::GuildStore;
use crate::incident_service::IncidentServiceImpl;
use crate::incidents::IncidentStore;
use crate::lobby::LobbyServiceImpl;
use crate::locations::LocationStore;
use crate::market::MarketStore;
use crate::news::NewsStore;
use crate::news_service::NewsServiceImpl;
use crate::overworld::OverworldServiceImpl;
use crate::rank_service::RankServiceImpl;
use crate::ranks::RankStore;
use crate::safety::{BlockStore, ReportStore};
use crate::sheet::SheetStore;
use crate::social::{Patience, Post, SocialServiceImpl};
use crate::story::{StoryServiceImpl, StoryStore};
use crate::trade_service::TradeServiceImpl;
use crate::trades::TradeStore;
use crate::world::battle_service_server::BattleServiceServer;
use crate::world::contest_service_server::ContestServiceServer;
use crate::world::errand_service_server::ErrandServiceServer;
use crate::world::feature_service_server::FeatureServiceServer;
use crate::world::incident_service_server::IncidentServiceServer;
use crate::world::lobby_service_server::LobbyServiceServer;
use crate::world::news_service_server::NewsServiceServer;
use crate::world::overworld_service_server::OverworldServiceServer;
use crate::world::rank_service_server::RankServiceServer;
use crate::world::social_service_server::SocialServiceServer;
use crate::world::story_service_server::StoryServiceServer;
use crate::world::trade_service_server::TradeServiceServer;

/// Pause before the server plays a turn, unless `HAKUREI_AI_PACE_MS` is set.
const DEFAULT_AI_PACE: Duration = Duration::from_millis(600);

/// Where the other servers reach this one. The operator sets the SDK's name, and
/// `HAKUREI_NODE_URL` still works for servers that run without it.
pub fn node_url() -> Option<String> {
    let set = [NODE_URL, "HAKUREI_NODE_URL"].map(|name| std::env::var(name).ok());
    set.into_iter().flatten().next()
}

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
    pub blocks: BlockStore,
    pub reports: ReportStore,
    pub guilds: GuildStore,
    pub bags: BagStore,
    pub trades: TradeStore,
    pub market: MarketStore,
    pub news: NewsStore,
    pub contests: ContestStore,
    pub incidents: IncidentStore,
    pub errands: ErrandStore,
    pub ranks: RankStore,
    pub post: Post,
    pub patience: Patience,
    pub practice_scenario: Option<String>,
    pub features: Features,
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
        let packs = hakurei_content::load().map_err(|e| format!("content packs: {e}"))?;
        Scripts::new(packs)?;
        tracing::info!(version = packs.version(), "content packs are ready");
        let pool = crate::db::connect().await?;
        let cluster = match (node_url(), &pool) {
            (Some(url), Some(pool)) => Cluster::new(pool, &url)?,
            (Some(_), None) => {
                tracing::warn!("{NODE_URL} has no effect without DATABASE_URL");
                Cluster::alone()
            }
            (None, _) => Cluster::alone(),
        };
        let features = Features::new(Flags::from_env().await?);
        let mut state = Self::with_features(pool, ai_pace, cluster, features);
        if let Ok(scenario) = std::env::var("HAKUREI_SCENARIO") {
            state.practice_scenario = Some(scenario);
        }
        Ok(state)
    }

    /// A server with every feature on.
    pub fn new(pool: Option<Pool>, ai_pace: Duration, cluster: Cluster) -> Self {
        Self::with_features(pool, ai_pace, cluster, Features::default())
    }

    /// Must run inside a Tokio runtime. Without a pool, nothing outlives the
    /// process. Panics if a content pack is wrong.
    pub fn with_features(
        pool: Option<Pool>,
        ai_pace: Duration,
        cluster: Cluster,
        features: Features,
    ) -> Self {
        let sheets = SheetStore::new(pool.clone());
        let story = StoryStore::new(pool.clone());
        let locations = LocationStore::new(pool.clone());
        let rules = BattleRules {
            ai_pace,
            sheets: sheets.clone(),
            story: story.clone(),
            locations: locations.clone(),
            features: features.clone(),
            scripts: Scripts::new(hakurei_content::catalog()).unwrap_or_else(|e| panic!("{e}")),
        };
        Self {
            battles: Battles::new(rules, pool.clone(), cluster.clone()),
            cluster,
            sheets,
            story,
            accounts: AccountStore::new(pool.clone()),
            locations,
            groups: GroupStore::new(pool.clone()),
            friends: FriendStore::new(pool.clone()),
            blocks: BlockStore::new(pool.clone()),
            reports: ReportStore::new(pool.clone()),
            guilds: GuildStore::new(pool.clone()),
            bags: BagStore::new(pool.clone()),
            trades: TradeStore::new(pool.clone()),
            market: MarketStore::new(pool.clone()),
            news: NewsStore::new(pool.clone()),
            contests: ContestStore::new(pool.clone()),
            incidents: IncidentStore::new(pool.clone()),
            errands: ErrandStore::new(pool.clone()),
            ranks: RankStore::new(pool.clone()),
            post: Post::new(pool, "social"),
            patience: Patience::default(),
            practice_scenario: None,
            features,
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
            features: self.features.clone(),
        }
    }

    pub fn overworld_service(&self) -> OverworldServiceImpl {
        OverworldServiceImpl {
            locations: self.locations.clone(),
            accounts: self.accounts.clone(),
            battles: self.battles.clone(),
            cluster: self.cluster.clone(),
            features: self.features.clone(),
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
            features: self.features.clone(),
            social: self.social_service(),
            ranks: self.ranks.clone(),
        }
    }

    pub fn rank_service(&self) -> RankServiceImpl {
        RankServiceImpl {
            social: self.social_service(),
            ranks: self.ranks.clone(),
        }
    }

    pub fn social_service(&self) -> SocialServiceImpl {
        SocialServiceImpl {
            accounts: self.accounts.clone(),
            locations: self.locations.clone(),
            sheets: self.sheets.clone(),
            groups: self.groups.clone(),
            friends: self.friends.clone(),
            blocks: self.blocks.clone(),
            reports: self.reports.clone(),
            trades: self.trades.clone(),
            guilds: self.guilds.clone(),
            battles: self.battles.clone(),
            post: self.post.clone(),
            cluster: self.cluster.clone(),
            patience: self.patience.clone(),
            features: self.features.clone(),
        }
    }

    pub fn trade_service(&self) -> TradeServiceImpl {
        TradeServiceImpl {
            social: self.social_service(),
            bags: self.bags.clone(),
            market: self.market.clone(),
            trades: self.trades.clone(),
            contests: self.contests.clone(),
        }
    }

    pub fn story_service(&self) -> StoryServiceImpl {
        StoryServiceImpl {
            story: self.story.clone(),
            locations: self.locations.clone(),
            features: self.features.clone(),
        }
    }

    pub fn news_service(&self) -> NewsServiceImpl {
        NewsServiceImpl {
            social: self.social_service(),
            news: self.news.clone(),
            contests: self.contests.clone(),
            incidents: self.incidents.clone(),
        }
    }

    pub fn errand_service(&self) -> ErrandServiceImpl {
        ErrandServiceImpl {
            social: self.social_service(),
            errands: self.errands.clone(),
        }
    }

    pub fn incident_service(&self) -> IncidentServiceImpl {
        IncidentServiceImpl {
            social: self.social_service(),
            incidents: self.incidents.clone(),
        }
    }

    pub fn contest_service(&self) -> ContestServiceImpl {
        ContestServiceImpl {
            social: self.social_service(),
            contests: self.contests.clone(),
        }
    }

    pub fn feature_service(&self) -> FeatureServiceImpl {
        FeatureServiceImpl {
            features: self.features.clone(),
        }
    }
}

type Guarded<S> = InterceptedService<S, Gate>;

/// All gRPC services, each wrapped in the shared OIDC interceptor.
pub struct Services {
    pub battle: Guarded<BattleServiceServer<BattleServiceImpl>>,
    pub lobby: Guarded<LobbyServiceServer<LobbyServiceImpl>>,
    pub overworld: Guarded<OverworldServiceServer<OverworldServiceImpl>>,
    pub social: Guarded<SocialServiceServer<SocialServiceImpl>>,
    pub story: Guarded<StoryServiceServer<StoryServiceImpl>>,
    pub trade: Guarded<TradeServiceServer<TradeServiceImpl>>,
    pub news: Guarded<NewsServiceServer<NewsServiceImpl>>,
    pub incident: Guarded<IncidentServiceServer<IncidentServiceImpl>>,
    pub rank: Guarded<RankServiceServer<RankServiceImpl>>,
    pub errand: Guarded<ErrandServiceServer<ErrandServiceImpl>>,
    pub contest: Guarded<ContestServiceServer<ContestServiceImpl>>,
    pub feature: Guarded<FeatureServiceServer<FeatureServiceImpl>>,
}

/// Build the services over `state`. They require a bearer token when
/// `SSO_ISSUER_URL` is configured; dev mode passes everything through.
pub async fn services(state: &ServerState) -> Result<Services, String> {
    let auth = Auth::from_env().await.inspect_err(|e| {
        tracing::error!(error = %e, "auth init failed (SSO_FAIL_CLOSED)");
    })?;
    // #211: every service shares one gate, which sheds load with
    // ResourceExhausted.
    let limit = |name, default| {
        let set = std::env::var(name).ok().and_then(|v| v.parse().ok());
        set.unwrap_or(default)
    };
    let guard = TransportGuard::new(
        limit("HAKUREI_MAX_CONCURRENT", DEFAULT_MAX_CONCURRENT),
        limit("HAKUREI_RATE_PER_SEC", DEFAULT_RATE_PER_SEC),
    );
    let gate = Gate::new(auth, guard);
    // #211: message-size bounds go on before the interceptor wraps the server,
    // because the wrapper does not expose them.
    let (decode, encode) = MESSAGE_SIZE_BOUNDS;
    Ok(Services {
        battle: InterceptedService::new(
            BattleServiceServer::new(state.battle_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        lobby: InterceptedService::new(
            LobbyServiceServer::new(state.lobby_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        overworld: InterceptedService::new(
            OverworldServiceServer::new(state.overworld_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        social: InterceptedService::new(
            SocialServiceServer::new(state.social_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        story: InterceptedService::new(
            StoryServiceServer::new(state.story_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        trade: InterceptedService::new(
            TradeServiceServer::new(state.trade_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        contest: InterceptedService::new(
            ContestServiceServer::new(state.contest_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        incident: InterceptedService::new(
            IncidentServiceServer::new(state.incident_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        rank: InterceptedService::new(
            RankServiceServer::new(state.rank_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        errand: InterceptedService::new(
            ErrandServiceServer::new(state.errand_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        news: InterceptedService::new(
            NewsServiceServer::new(state.news_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate.clone(),
        ),
        feature: InterceptedService::new(
            FeatureServiceServer::new(state.feature_service())
                .max_decoding_message_size(decode)
                .max_encoding_message_size(encode),
            gate,
        ),
    })
}

/// Serve `state` on `listener` until `stop` resolves. Then hand the battles to
/// the other servers, and finish what is still open.
pub async fn serve(
    state: &ServerState,
    server: Server,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
) -> Result<(), String> {
    let services = services(state).await?;
    let routes = Routes::new(services.battle)
        .add_service(services.lobby)
        .add_service(services.overworld)
        .add_service(services.social)
        .add_service(services.story)
        .add_service(services.trade)
        .add_service(services.news)
        .add_service(services.incident)
        .add_service(services.errand)
        .add_service(services.rank)
        .add_service(services.contest)
        .add_service(services.feature);
    hakurei_gameserver::serve::serve(&state.cluster, routes, server, listener, stop).await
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
