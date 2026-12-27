//! Battles outlive the server that runs them (ADR-004). These tests need a
//! Postgres database: set `DATABASE_URL` and pass `--include-ignored`.

mod common;

use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use common::{REIMU, req, start, state};
use hakurei_agent::{AgentMode, BattleClient, ScriptedPolicy, run_agent};
use hakurei_server::ServerState;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::{Coord, EndTurnRequest, GetStateRequest, MoveRequest};
use sqlx::PgPool;
use tonic::Code;

async fn pool() -> PgPool {
    hakurei_server::db::connect()
        .await
        .expect("database")
        .expect("set DATABASE_URL to run this test")
}

/// A subject no other test or earlier run has used.
fn player(name: &str) -> String {
    format!("{name}-{}", rand::random::<u32>())
}

/// A server whose enemies take long enough to be interrupted.
fn slow(pool: &PgPool) -> ServerState {
    ServerState::new(Some(pool.clone()), Duration::from_millis(200))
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
async fn two_servers_cannot_overwrite_each_other() {
    let pool = pool().await;
    let player = player("split");
    let (a, b) = (slow(&pool), slow(&pool));
    let battle_id = start(&a, &player, REIMU).await;
    assert_eq!(state(&b, battle_id).await.tick, 0, "both hold the battle");

    let step = |x, y| MoveRequest {
        battle_id,
        actor: 0,
        path: vec![Coord { x, y }],
    };
    let (svc_a, svc_b) = (a.battle_service(), b.battle_service());
    let moved = svc_a.r#move(req(&player, step(1, 0))).await.unwrap();
    assert!(moved.into_inner().accepted);

    let stale = svc_b.r#move(req(&player, step(0, 1))).await.unwrap_err();
    assert_eq!(stale.code(), Code::Unavailable);
    let seen = state(&b, battle_id).await;
    assert_eq!(seen.tick, 1, "the refused server caught up");
    assert_eq!(seen.entities[0].pos, Some(Coord { x: 1, y: 0 }));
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

struct Server(Child);

impl Server {
    /// Run the real binary, and wait until it answers.
    async fn run(addr: &str) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_hakurei-server"))
            .args(["--addr", addr])
            .env("HAKUREI_AI_PACE_MS", "20")
            .stderr(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .expect("server binary");
        let server = Server(child);
        for _ in 0..200 {
            if tokio::net::TcpStream::connect(addr).await.is_ok() {
                return server;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the server never listened on {addr}");
    }
}

impl Drop for Server {
    /// SIGKILL: the server gets no chance to save anything.
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn killing_the_server_loses_no_answered_command() {
    let pool = pool().await;
    let player = player("survivor");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .unwrap()
        .port();
    let addr = format!("127.0.0.1:{port}");

    let mut battle_id = 0;
    let mut last_tick = 0;
    let mut winner = None;
    let mut kills = 0;
    for _ in 0..100 {
        let server = Server::run(&addr).await;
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
        drop(server);
        if winner.is_some() {
            break;
        }
        kills += 1;
    }
    assert!(winner.is_some(), "the battle never ended");
    assert!(kills >= 2, "only {kills} kills before the battle ended");

    let state = ServerState::new(Some(pool), Duration::ZERO);
    let sheet = state.sheets.load(&player).await.unwrap();
    assert_eq!(sheet.plays["skirmish"], 1, "paid exactly once");
    assert!(sheet.xp > 0);
}
