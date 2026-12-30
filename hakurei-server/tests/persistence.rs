//! Battles outlive the server that runs them (ADR-004). These tests need a
//! Postgres database: set `DATABASE_URL` and pass `--include-ignored`.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::process::{Process, free_addr};
use common::{REIMU, player, req, start, state};
use hakurei_agent::{AgentMode, BattleClient, ScriptedPolicy, run_agent};
use hakurei_gameserver::pg::Pool;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::{Coord, EndTurnRequest, GetStateRequest, MoveRequest};
use tonic::Code;

async fn pool() -> Pool {
    hakurei_server::db::connect()
        .await
        .expect("database")
        .expect("set DATABASE_URL to run this test")
}

fn with_pool(pool: &Pool, ai_pace: Duration) -> ServerState {
    let mut server = ServerState::new(Some(pool.clone()), ai_pace, Cluster::alone());
    server.practice_scenario = Some("skirmish".into());
    server
}

/// A server whose enemies take long enough to be interrupted.
fn slow(pool: &Pool) -> ServerState {
    with_pool(pool, Duration::from_millis(200))
}

async fn end_turn(server: &ServerState, subject: &str, battle_id: u64) -> Result<bool, Code> {
    server
        .battle_service()
        .end_turn(req(subject, EndTurnRequest { battle_id }))
        .await
        .map(|r| r.into_inner().accepted)
        .map_err(|e| e.code())
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn another_server_continues_a_battle_in_an_enemy_turn() {
    let pool = pool().await;
    let player = player("mover");
    let first = slow(&pool);
    let id = start(&first, &player, REIMU).await;
    assert_eq!(end_turn(&first, &player, id).await, Ok(true));
    assert_eq!(end_turn(&first, &player, id).await, Ok(true));
    let before = state(&first, id).await;
    assert_eq!(before.active_entity, 2, "an enemy is about to act");

    let second = slow(&pool);
    let loaded = state(&second, id).await;
    assert_eq!(loaded.entities, before.entities);
    assert_eq!((loaded.tick, loaded.active_entity), (before.tick, 2));
    // Nobody commands anything, yet the enemies take their turns.
    tokio::time::timeout(Duration::from_secs(10), async {
        while state(&second, id).await.active_entity >= 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the enemy turn continues");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn two_servers_holding_one_battle_lose_no_command() {
    let pool = pool().await;
    let player = player("split");
    // Both are alone, so each believes that it owns every battle.
    let (a, b) = (slow(&pool), slow(&pool));
    let battle_id = start(&a, &player, REIMU).await;
    assert_eq!(state(&b, battle_id).await.tick, 0, "both hold the battle");

    let step = MoveRequest {
        battle_id,
        actor: 0,
        path: vec![Coord { x: 1, y: 0 }],
    };
    let moved = a.battle_service().r#move(req(&player, step)).await;
    assert!(moved.unwrap().into_inner().accepted);
    // B's copy is out of date. Its command must land on top of A's move.
    assert_eq!(end_turn(&b, &player, battle_id).await, Ok(true));
    let seen = state(&b, battle_id).await;
    assert_eq!((seen.tick, seen.active_entity), (2, 1));
    assert_eq!(seen.entities[0].pos, Some(Coord { x: 1, y: 0 }));
    // And A's next one on top of that.
    assert_eq!(end_turn(&a, &player, battle_id).await, Ok(true));
    assert_eq!(state(&a, battle_id).await.tick, 3);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn unsaved_command_changes_nothing() {
    let pool = pool().await;
    let player = player("offline");
    let server = slow(&pool);
    let id = start(&server, &player, REIMU).await;
    pool.close().await;
    assert_eq!(end_turn(&server, &player, id).await, Err(Code::Unavailable));
    assert_eq!(state(&server, id).await.tick, 0);
}

/// #317: a new build replaces the one for the same character only.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn builds_are_kept_per_character() {
    let pool = pool().await;
    let player = player("builder");
    let server = slow(&pool);
    start(&server, &player, REIMU).await;
    let build = |cards: &[(&str, u32)]| -> HashMap<String, u32> {
        cards.iter().map(|(c, n)| (c.to_string(), *n)).collect()
    };
    let reimu = ["Dream Seal".to_string(), "Evil-Expelling".to_string()];
    let marisa = ["Love Sign".to_string()];
    for (cards, points) in [
        (&reimu[..], build(&[("Dream Seal", 3)])),
        (&marisa[..], build(&[("Love Sign", 2)])),
        (&reimu[..], build(&[("Evil-Expelling", 1)])),
    ] {
        let saved = server.sheets.save_build(&player, cards, &points).await;
        saved.unwrap();
    }
    let mut sheet = server.sheets.load(&player).await.unwrap();
    sheet.losses = build(&[("skirmish", 2)]);
    server.sheets.save(&player, &sheet).await.unwrap();
    assert_eq!(server.sheets.load(&player).await.unwrap(), sheet);
    let expected = build(&[("Love Sign", 2), ("Evil-Expelling", 1)]);
    assert_eq!(sheet.spell_points, expected);
}

/// Issue #106: a damaged battle is an error, never a silently fresh one.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn damaged_battle_is_refused() {
    let pool = pool().await;
    let id = start(&slow(&pool), &player("damaged"), REIMU).await;
    sqlx::query("UPDATE battle SET state = '{\"tick\": \"x\"}' WHERE id = $1")
        .bind(id as i64)
        .execute(&pool)
        .await
        .unwrap();
    let refused = slow(&pool)
        .battle_service()
        .get_state(req("a", GetStateRequest { battle_id: id }))
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Code::Unavailable);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn killing_the_server_loses_no_answered_command() {
    let pool = pool().await;
    let player = player("survivor");
    let addr = free_addr();
    let url = std::env::var("DATABASE_URL").unwrap();

    let mut battle_id = 0;
    let mut last_tick = 0;
    let mut winner = None;
    let mut kills = 0;
    for _ in 0..100 {
        let server = Process::start(&addr, &url, false).await;
        let mut client = BattleClient::connect(&addr, &player).await.unwrap();
        if battle_id == 0 {
            client.start_battle(REIMU).await.unwrap();
            battle_id = client.battle_id;
        }
        client.battle_id = battle_id;
        let resumed = client.get_state().await.unwrap();
        assert!(
            resumed.tick >= last_tick,
            "tick {} was answered, but the battle resumed at {}",
            last_tick,
            resumed.tick
        );
        let mode = AgentMode::Bounded { cap: 5 };
        let seen = run_agent(&mut client, &ScriptedPolicy, &[0, 1], mode, 0)
            .await
            .unwrap();
        let now = client.get_state().await.unwrap();
        last_tick = now.tick;
        winner = seen.winner.or(now.winner);
        // SIGKILL: the server gets no chance to save anything.
        drop(server);
        if winner.is_some() {
            break;
        }
        kills += 1;
    }
    assert!(winner.is_some(), "the battle never ended");
    assert!(kills >= 2, "only {kills} kills before the battle ended");

    let state = with_pool(&pool, Duration::ZERO);
    let sheet = state.sheets.load(&player).await.unwrap();
    assert_eq!(sheet.plays["skirmish"], 1, "paid exactly once");
    assert!(sheet.xp > 0);
}
