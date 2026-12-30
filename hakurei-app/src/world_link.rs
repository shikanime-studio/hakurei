//! The client's link to the overworld: where the player stands, who is around,
//! and the walks they ask for. It runs from sign-in until the app closes, so it
//! also keeps the sign-in fresh for the battle connection.

use std::sync::Arc;
use std::time::{Duration, Instant};

use hakurei_client::world::feature_service_client::FeatureServiceClient;
use hakurei_client::world::lobby_service_client::LobbyServiceClient;
use hakurei_client::world::overworld_service_client::OverworldServiceClient;
use hakurei_client::world::{
    self, Feature, GetFeaturesRequest, GetProgressRequest, GetProgressResponse, GiveUpRequest,
    Location, LookAroundRequest, Occupant, WalkRequest,
};
use hakurei_core::world::grid::Coord;
use tokio::sync::mpsc;

use crate::net::{TokenSlot, auth_interceptor, refresh_if_due};
use hakurei_login::session_store::{self, SessionStore};
use hakurei_login::{AuthConfig, Session};

/// How often to ask who is around.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How often to ask what is switched off.
const FEATURES_EVERY: Duration = Duration::from_secs(10);

pub enum WorldCommand {
    Walk(Coord),
    /// Give up the battle the player is in.
    GiveUp,
    /// A battle ended or the player came back from it. It may have moved them and
    /// given them XP.
    Return,
}

pub enum WorldUpdate {
    /// The answer to a walk or to giving up.
    Arrived(Location),
    /// Where the player stands, from a regular look.
    Here(Location),
    Others(Vec<Occupant>),
    /// The player's XP, level and builds, at the start and after each battle.
    Sheet(GetProgressResponse),
    /// What is switched off for the player, now and then.
    Off(Vec<Feature>),
    /// Which rules and story the server plays by (`Catalog::version`).
    Content(String),
    /// The server refused a walk. `Here` with the true position follows.
    Refused(String),
    /// The server could not be reached with a walk.
    Unanswered,
    Offline(String),
}

pub fn spawn(
    addr: String,
    token: TokenSlot,
    mut session: Option<Session>,
    sso: Option<AuthConfig>,
    store: Arc<dyn SessionStore>,
    mut commands: mpsc::UnboundedReceiver<WorldCommand>,
    updates: mpsc::UnboundedSender<WorldUpdate>,
) {
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("overworld runtime");
        runtime.block_on(async move {
            let endpoint = match hakurei_client::endpoint(&addr) {
                Ok(endpoint) => endpoint,
                Err(e) => {
                    let _ = updates.send(WorldUpdate::Offline(format!("bad address {addr}: {e}")));
                    return;
                }
            };
            // Connects with the first request.
            let connect = || {
                let channel = endpoint.connect_lazy();
                let interceptor = || auth_interceptor(token.clone());
                (
                    OverworldServiceClient::with_interceptor(channel.clone(), interceptor()),
                    LobbyServiceClient::with_interceptor(channel.clone(), interceptor()),
                    FeatureServiceClient::with_interceptor(channel, interceptor()),
                )
            };
            let (mut overworld, mut lobby, mut features) = connect();
            let mut asked: Option<Instant> = None;
            let mut look = tokio::time::interval(LOOK_EVERY);
            look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            let mut ask_level = true;
            loop {
                let command = tokio::select! {
                    biased;
                    command = commands.recv() => match command {
                        Some(command) => Some(command),
                        None => return,
                    },
                    _ = look.tick() => None,
                };
                if let Some(new) = refresh_if_due(sso.as_ref(), session.as_ref(), &token).await {
                    // The provider may replace the refresh token with each use.
                    session_store::persist(&*store, &new);
                    session = Some(new);
                }
                let moved = match command {
                    Some(WorldCommand::Walk(Coord { x, y })) => {
                        let target = Some(world::Coord { x, y });
                        Some(overworld.walk(WalkRequest { target }).await)
                    }
                    Some(WorldCommand::GiveUp) => Some(overworld.give_up(GiveUpRequest {}).await),
                    Some(WorldCommand::Return) => {
                        ask_level = true;
                        None
                    }
                    None => None,
                };
                match moved {
                    Some(Ok(there)) => {
                        let _ = updates.send(WorldUpdate::Arrived(there.into_inner()));
                        continue;
                    }
                    Some(Err(e)) if e.code() == tonic::Code::Unavailable => {
                        let _ = updates.send(WorldUpdate::Unanswered);
                    }
                    Some(Err(e)) => {
                        let _ = updates.send(WorldUpdate::Refused(e.message().to_string()));
                    }
                    None => {}
                }
                match overworld.look_around(LookAroundRequest {}).await {
                    Ok(around) => {
                        let around = around.into_inner();
                        if let Some(here) = around.here {
                            let _ = updates.send(WorldUpdate::Here(here));
                        }
                        let _ = updates.send(WorldUpdate::Others(around.others));
                    }
                    Err(e) => {
                        let _ = updates.send(WorldUpdate::Offline(e.message().to_string()));
                        // This server may be cut off while others still work.
                        (overworld, lobby, features) = connect();
                        continue;
                    }
                }
                if ask_level && let Ok(sheet) = lobby.get_progress(GetProgressRequest {}).await {
                    ask_level = false;
                    let _ = updates.send(WorldUpdate::Sheet(sheet.into_inner()));
                }
                if asked.is_none_or(|at| at.elapsed() >= FEATURES_EVERY) {
                    asked = Some(Instant::now());
                    // An older server does not know the question, and has all on.
                    if let Ok(answer) = features.get_features(GetFeaturesRequest {}).await {
                        let answer = answer.into_inner();
                        let off = answer.off().collect();
                        let _ = updates.send(WorldUpdate::Off(off));
                        let version = answer.content_version;
                        let _ = updates.send(WorldUpdate::Content(version));
                    }
                }
            }
        });
    });
}
