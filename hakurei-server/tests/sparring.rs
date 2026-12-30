//! Two players spar: one asks, the other answers, and nothing is at stake.

mod common;

use std::time::Duration;

use common::*;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::{
    BeginRequest, BlockPlayerRequest, DeclineSparRequest, EndTurnRequest, GetLocationRequest,
    GetProfileRequest, GetProgressRequest, GiveUpRequest, Location, LookAroundRequest,
    SelectCharacterRequest,
};
use tonic::{Code, Status};

async fn location(server: &ServerState, subject: &str) -> Location {
    let request = req(subject, GetLocationRequest {});
    let there = server.overworld_service().get_location(request).await;
    there.unwrap().into_inner()
}

async fn select(
    server: &ServerState,
    subject: &str,
    request: SelectCharacterRequest,
) -> Result<u64, Status> {
    let lobby = server.lobby_service();
    let joined = lobby.select_character(req(subject, request)).await?;
    Ok(joined.into_inner().battle_id)
}

async fn ask(server: &ServerState, subject: &str, number: u64) -> Result<u64, Status> {
    let request = SelectCharacterRequest {
        class: MARISA,
        spar_with: Some(number),
        ..Default::default()
    };
    select(server, subject, request).await
}

async fn accept(server: &ServerState, subject: &str, battle: u64) -> Result<u64, Status> {
    let request = SelectCharacterRequest {
        class: MARISA,
        battle_id: Some(battle),
        ..Default::default()
    };
    select(server, subject, request).await
}

async fn decline(server: &ServerState, subject: &str, battle_id: u64) -> Result<(), Code> {
    let request = req(subject, DeclineSparRequest { battle_id });
    let declined = server.lobby_service().decline_spar(request).await;
    declined.map(|_| ()).map_err(|e| e.code())
}

async fn give_up(server: &ServerState, subject: &str) {
    let request = req(subject, GiveUpRequest {});
    server.overworld_service().give_up(request).await.unwrap();
}

async fn end_turn(server: &ServerState, subject: &str, battle_id: u64) -> Result<bool, Code> {
    let request = req(subject, EndTurnRequest { battle_id });
    let ended = server.battle_service().end_turn(request).await;
    ended.map(|r| r.into_inner().accepted).map_err(|e| e.code())
}

async fn xp(server: &ServerState, subject: &str) -> u64 {
    let request = req(subject, GetProgressRequest {});
    let sheet = server.lobby_service().get_progress(request).await;
    sheet.unwrap().into_inner().xp
}

/// A player who is around, and their number.
async fn around(server: &ServerState, name: &str) -> (String, u64) {
    let subject = player(name);
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let profile = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(profile).await;
    (subject, me.unwrap().into_inner().number)
}

/// Two servers with one database.
async fn servers() -> [ServerState; 2] {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "DATABASE_URL is not set");
    [(), ()].map(|()| ServerState::new(pool.clone(), Duration::ZERO, Cluster::alone()))
}

const OUTSIDE: &str = "mansion_hall";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn two_players_spar_for_nothing() {
    let [here, there] = servers().await;
    let ((a, a_number), (b, b_number)) = (around(&here, "a").await, around(&here, "b").await);
    let peaceful = ask(&here, &a, b_number).await.unwrap_err();
    assert_eq!(peaceful.code(), Code::FailedPrecondition, "{peaceful}");
    walk_to(&here, &a, OUTSIDE).await;
    let far = ask(&here, &a, b_number).await.unwrap_err();
    assert!(far.message().contains("too far"), "{far}");
    walk_to(&here, &b, OUTSIDE).await;
    let alone = ask(&here, &a, a_number).await.unwrap_err();
    assert_eq!(alone.code(), Code::InvalidArgument);

    let before = (location(&here, &a).await, location(&here, &b).await);
    let battle = ask(&here, &a, b_number).await.unwrap();
    let waits = state(&here, battle).await;
    assert!(waits.sparring && waits.waiting && waits.time_left_ms > Some(50_000));
    // The one who asked cannot begin against somebody who is not there.
    let begin = req(&a, BeginRequest { battle_id: battle });
    assert!(here.battle_service().begin(begin).await.is_err());
    let (c, _) = around(&here, "c").await;
    walk_to(&here, &c, OUTSIDE).await;
    let stranger = accept(&here, &c, battle).await.unwrap_err();
    assert_eq!(stranger.code(), Code::PermissionDenied);
    assert_eq!(
        decline(&here, &c, battle).await,
        Err(Code::PermissionDenied)
    );

    assert_eq!(accept(&there, &b, battle).await.unwrap(), battle);
    assert_eq!(location(&here, &b).await.battle_id, Some(battle));
    let begun = state(&there, battle).await;
    assert!(!begun.waiting && begun.time_left_ms.is_some());
    let side = |id: usize| begun.entities[id].faction;
    assert_ne!(side(0), side(1));
    let turn = end_turn(&there, &a, battle).await;
    assert_eq!(turn, Err(Code::PermissionDenied), "b begins");
    assert_eq!(end_turn(&there, &b, battle).await, Ok(true));
    assert_eq!(end_turn(&there, &a, battle).await, Ok(true));

    give_up(&here, &a).await;
    let over = state(&here, battle).await;
    assert_eq!(over.winner, Some(over.entities[0].faction), "b wins");
    assert_eq!((xp(&here, &a).await, xp(&here, &b).await), (0, 0));
    let after = (location(&here, &a).await, location(&here, &b).await);
    assert_eq!(after, before, "the loser is not sent to the shrine");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn who_asks_to_spar_is_free_again_without_an_answer() {
    let [here, there] = servers().await;
    let ((a, a_number), (b, b_number)) = (around(&here, "a").await, around(&here, "b").await);
    for subject in [&a, &b] {
        walk_to(&here, subject, OUTSIDE).await;
    }
    let before = location(&here, &a).await;

    let battle = ask(&here, &a, b_number).await.unwrap();
    assert_eq!(decline(&there, &b, battle).await, Ok(()));
    let over = state(&there, battle).await;
    assert!(over.called_off && !over.waiting && over.winner.is_none());
    assert_eq!(location(&here, &a).await, before);
    let late = accept(&here, &b, battle).await.unwrap_err();
    assert_eq!(late.code(), Code::FailedPrecondition, "{late}");
    assert_eq!(location(&here, &b).await.battle_id, None);

    let battle = ask(&there, &a, b_number).await.unwrap();
    give_up(&here, &a).await;
    assert!(state(&here, battle).await.called_off);
    assert_eq!(location(&here, &a).await, before);

    // Somebody who is blocked learns nothing of it, and nobody is called.
    let block = BlockPlayerRequest { number: a_number };
    let social = here.social_service();
    social.block_player(req(&b, block)).await.unwrap();
    let battle = ask(&here, &a, b_number).await.unwrap();
    assert!(state(&here, battle).await.waiting);
}
