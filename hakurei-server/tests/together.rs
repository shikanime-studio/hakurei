//! A group fights at an encounter: the battle waits for them, both are tied to
//! it, and it goes on when one of them gives up.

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
    AnswerInvitationRequest, BattleCall, BeginRequest, EndTurnRequest, GetGroupRequest,
    GetLocationRequest, GetProfileRequest, GetStateRequest, GiveUpRequest, InviteRequest, Location,
    LookAroundRequest, SelectCharacterRequest,
};
use tonic::{Code, Status};

async fn location(server: &ServerState, subject: &str) -> Location {
    let request = req(subject, GetLocationRequest {});
    let there = server.overworld_service().get_location(request).await;
    there.unwrap().into_inner()
}

/// Start a battle where `subject` stands and call their group.
async fn call(server: &ServerState, subject: &str) -> u64 {
    let request = SelectCharacterRequest {
        class: REIMU,
        with_group: true,
        ..Default::default()
    };
    let lobby = server.lobby_service();
    let started = lobby.select_character(req(subject, request)).await;
    started.unwrap().into_inner().battle_id
}

async fn join(server: &ServerState, subject: &str, battle_id: u64) -> Result<u32, Status> {
    let request = SelectCharacterRequest {
        class: MARISA,
        battle_id: Some(battle_id),
        ..Default::default()
    };
    let lobby = server.lobby_service();
    let joined = lobby.select_character(req(subject, request)).await?;
    Ok(joined.into_inner().entity)
}

async fn end_turn(server: &ServerState, subject: &str, battle_id: u64) -> Result<bool, Code> {
    let request = req(subject, EndTurnRequest { battle_id });
    let ended = server.battle_service().end_turn(request).await;
    ended.map(|r| r.into_inner().accepted).map_err(|e| e.code())
}

/// The battle that the others of the player's group wait in.
async fn called(server: &ServerState, subject: &str) -> Option<BattleCall> {
    let request = req(subject, GetGroupRequest {});
    let group = server.social_service().get_group(request).await;
    let members = group.unwrap().into_inner().members;
    members.into_iter().find_map(|member| member.call)
}

async fn give_up(server: &ServerState, subject: &str) -> Location {
    let request = req(subject, GiveUpRequest {});
    let there = server.overworld_service().give_up(request).await;
    there.unwrap().into_inner()
}

/// Two players who are around, in one group.
async fn group(server: &ServerState) -> (String, String) {
    let (a, b) = (player("a"), player("b"));
    let social = server.social_service();
    let mut players = Vec::new();
    for subject in [&a, &b] {
        let look = req(subject, LookAroundRequest {});
        server.overworld_service().look_around(look).await.unwrap();
        let me = social.get_profile(req(subject, GetProfileRequest {})).await;
        players.push(me.unwrap().into_inner());
    }
    let name = players[1].name.clone();
    let invite = req(&a, InviteRequest { name });
    social.invite(invite).await.unwrap();
    let answer = AnswerInvitationRequest {
        from: players[0].number,
        accept: true,
    };
    social.answer_invitation(req(&b, answer)).await.unwrap();
    (a, b)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_group_fights_together() {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "DATABASE_URL is not set");
    let server = || ServerState::new(pool.clone(), Duration::ZERO, Cluster::alone());
    // Two servers, which take the battle from each other.
    let (here, there) = (server(), server());
    let (a, b) = group(&here).await;
    walk_to(&here, &a, "mansion_hall").await;
    assert_eq!(called(&there, &b).await, None);

    let battle_id = call(&here, &a).await;
    let waits = state(&here, battle_id).await;
    assert!(waits.waiting && waits.time_left_ms > Some(50_000));
    let early = end_turn(&here, &a, battle_id).await;
    assert_eq!(early, Err(Code::FailedPrecondition));
    let call_ = called(&there, &b).await.expect("b is called");
    assert_eq!((call_.battle_id, call_.class), (battle_id, MARISA));

    let far = join(&there, &b, battle_id).await.unwrap_err();
    assert_eq!(far.code(), Code::FailedPrecondition, "{far}");
    assert!(state(&here, battle_id).await.waiting);
    walk_to(&there, &b, "mansion_hall").await;
    assert_eq!(join(&there, &b, battle_id).await.unwrap(), 1);
    assert_eq!(called(&there, &b).await, None);
    assert_eq!(location(&here, &b).await.battle_id, Some(battle_id));

    let begun = state(&there, battle_id).await;
    assert!(!begun.waiting && begun.time_left_ms.is_some());
    let player = |id: usize| begun.entities[id].player.as_ref().map(|p| p.number);
    assert!(player(0).is_some() && player(1).is_some());
    assert!(player(0) != player(1) && player(2).is_none());
    let not_yours = end_turn(&there, &b, battle_id).await;
    assert_eq!(not_yours, Err(Code::PermissionDenied));

    // They never act, so they lose together.
    let mut turns = 0;
    while state(&here, battle_id).await.winner.is_none() {
        let _ = end_turn(&here, &a, battle_id).await;
        let _ = end_turn(&here, &b, battle_id).await;
        turns += 1;
        assert!(turns < 20_000, "the battle does not end");
    }
    for subject in [&a, &b] {
        let after = location(&here, subject).await;
        assert_eq!(after.zone_id, "hakurei_shrine");
        assert_eq!(after.battle_id, None);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_battle_goes_on_when_one_gives_up() {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "DATABASE_URL is not set");
    let server = ServerState::new(pool, Duration::ZERO, Cluster::alone());
    let (a, b) = group(&server).await;
    for subject in [&a, &b] {
        walk_to(&server, subject, "mansion_hall").await;
    }
    let battle_id = call(&server, &a).await;
    join(&server, &b, battle_id).await.unwrap();

    let shrine = give_up(&server, &a).await;
    assert_eq!(
        (shrine.zone_id.as_str(), shrine.battle_id),
        ("hakurei_shrine", None)
    );
    let left = end_turn(&server, &a, battle_id).await;
    assert_eq!(left, Err(Code::PermissionDenied));
    assert_eq!(location(&server, &b).await.battle_id, Some(battle_id));
    assert_eq!(end_turn(&server, &b, battle_id).await, Ok(true));
    assert_eq!(state(&server, battle_id).await.time_left_ms, None);

    let shrine = give_up(&server, &b).await;
    assert_eq!(shrine.battle_id, None);
    let gone = end_turn(&server, &b, battle_id).await;
    assert_eq!(gone, Err(Code::NotFound));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn nobody_waits_longer_than_they_want() {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "DATABASE_URL is not set");
    let server = ServerState::new(pool, Duration::ZERO, Cluster::alone());
    let (a, b) = group(&server).await;
    walk_to(&server, &a, "mansion_hall").await;
    let battle_id = call(&server, &a).await;
    let begin = |subject: &str| req(subject, BeginRequest { battle_id });
    let battles = server.battle_service();
    let other = battles.begin(begin(&b)).await.unwrap_err();
    assert_eq!(other.code(), Code::PermissionDenied);
    battles.begin(begin(&a)).await.unwrap();
    assert_eq!(called(&server, &b).await, None);
    assert_eq!(end_turn(&server, &a, battle_id).await, Ok(true));

    // The one who fights cannot be called.
    walk_to(&server, &b, "mansion_hall").await;
    let own = call(&server, &b).await;
    assert!(!state(&server, own).await.waiting);
}

/// A bug that strikes with every turn of the server leaves nothing to play.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn players_can_leave_a_battle_that_only_crashes() {
    let pool = hakurei_server::db::connect().await.unwrap();
    let server = || ServerState::new(pool.clone(), Duration::ZERO, Cluster::alone());
    let before = server();
    let (a, b) = group(&before).await;
    for subject in [&a, &b] {
        walk_to(&before, subject, "mansion_hall").await;
    }
    let battle_id = call(&before, &a).await;
    join(&before, &b, battle_id).await.unwrap();

    // It is the server's turn, and the counter of turns overflows.
    let overflow = "UPDATE battle SET revision = revision + 1, state = jsonb_set(jsonb_set(state, \
         '{world,active_entity}', '99'), '{world,tick}', '18446744073709551615') WHERE id = $1";
    let changed = sqlx::query(overflow).bind(battle_id as i64);
    let changed = changed.execute(pool.as_ref().unwrap()).await.unwrap();
    assert_eq!(changed.rows_affected(), 1);
    let server = server();
    let look = || req(&a, GetStateRequest { battle_id });
    let mut looks = 0;
    let broken = loop {
        match server.battle_service().get_state(look()).await {
            Ok(_) => tokio::time::sleep(Duration::from_millis(20)).await,
            Err(e) => break e,
        }
        looks += 1;
        assert!(looks < 200, "the battle goes on");
    };
    assert_eq!(broken.code(), Code::Unavailable, "{broken}");

    for subject in [&a, &b] {
        assert_eq!(give_up(&server, subject).await.battle_id, None);
    }
}
