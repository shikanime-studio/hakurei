//! Several real servers share one Gensokyo (ADR-0011): one that joins takes
//! over battles, and one that stops, dies or freezes loses none. These tests
//! need a Postgres database: set `DATABASE_URL` and pass `--include-ignored`.

mod common;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use common::process::{Process, free_addr};
use common::{REIMU, player};
use hakurei_agent::policy::DecidePolicy as _;
use hakurei_agent::view::WorldView;
use hakurei_agent::{BattleClient, ScriptedPolicy};
use hakurei_client::world::overworld_service_client::OverworldServiceClient;
use hakurei_client::world::{Coord, GetLocationRequest, WalkRequest, World};
use hakurei_server::cluster::{BEAT, owner_of};
use sqlx::PgPool;
use tokio::task::JoinSet;
use tokio_stream::StreamExt;
use tonic::Status;

/// Tables of its own for one test, because all servers that share a database
/// form one cluster. Returns the URL that leads to them.
async fn database() -> (PgPool, String) {
    let url = std::env::var("DATABASE_URL").expect("set DATABASE_URL to run this test");
    let schema = format!("cluster_{}", rand::random::<u32>());
    let admin = PgPool::connect(&url).await.expect("database");
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{separator}options=-csearch_path%3D{schema}");
    (PgPool::connect(&url).await.unwrap(), url)
}

/// Start `n` battles, each with a player of its own.
async fn battles(server: &Process, n: usize) -> Vec<BattleClient> {
    let mut clients = Vec::new();
    for _ in 0..n {
        let mut client = BattleClient::connect(&server.addr, &player("p"))
            .await
            .unwrap();
        client.start_battle(REIMU).await.unwrap();
        clients.push(client);
    }
    clients
}

struct Finished {
    subject: String,
    /// Requests that failed and had to be repeated.
    errors: usize,
}

/// Play one battle to its end. Unlike `run_agent`, count every failure.
async fn play_one(mut client: BattleClient) -> Finished {
    let give_up = Instant::now() + Duration::from_secs(60);
    let mut errors = 0;
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let result: anyhow::Result<bool> = async {
            let world = client.get_state().await?;
            if world.winner.is_none() && world.active_entity <= 1 {
                let view = WorldView::from_proto(&world);
                let command = ScriptedPolicy.decide(&view, world.active_entity);
                if !client.apply(command).await? {
                    client.end_turn().await?;
                }
            }
            Ok(world.winner.is_some())
        }
        .await;
        match result {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => {
                eprintln!("battle {}: {e:#}", client.battle_id);
                errors += 1;
            }
        }
        assert!(
            Instant::now() < give_up,
            "battle {} never ended",
            client.battle_id
        );
    }
    Finished {
        subject: client.subject,
        errors,
    }
}

fn play(clients: &[BattleClient]) -> JoinSet<Finished> {
    clients.iter().cloned().map(play_one).collect()
}

async fn next_tick(worlds: &mut (impl StreamExt<Item = Result<World, Status>> + Unpin)) -> u64 {
    tokio::time::timeout(Duration::from_secs(5), worlds.next())
        .await
        .expect("the stream shows every change soon")
        .unwrap()
        .unwrap()
        .tick
}

/// How many of the battles each server owns.
fn shares(clients: &[BattleClient], servers: &[&Process]) -> Vec<usize> {
    let mut urls: Vec<_> = servers.iter().map(|s| s.url()).collect();
    urls.sort();
    let owned = |s: &&Process| {
        let owned = |c: &&BattleClient| owner_of(c.battle_id, &urls) == Some(&s.url());
        clients.iter().filter(owned).count()
    };
    servers.iter().map(owned).collect()
}

/// Every battle was paid exactly once.
async fn assert_paid_once(db: &PgPool, finished: &[Finished]) {
    let sheets: BTreeMap<String, i64> =
        sqlx::query_as("SELECT subject, (plays->>'skirmish')::bigint FROM character_sheet")
            .fetch_all(db)
            .await
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(sheets.len(), finished.len());
    for game in finished {
        assert_eq!(sheets[&game.subject], 1, "{}", game.subject);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn joining_and_stopping_servers_disturb_nobody() {
    let (db, url) = database().await;
    let a = Process::start(&free_addr(), &url, true).await;
    let clients = battles(&a, 30).await;
    // One watcher that never reconnects.
    let mut watcher = clients[0].clone();
    let watched = tokio::spawn(async move {
        let mut worlds = watcher.subscribe().await.unwrap();
        while let Some(world) = worlds.next().await {
            if world.expect("the stream never breaks").winner.is_some() {
                return;
            }
        }
        panic!("the stream ended before the battle");
    });
    let games = play(&clients);

    let mut b = Process::start(&free_addr(), &url, true).await;
    let shares = shares(&clients, &[&a, &b]);
    assert!(shares.iter().all(|n| *n >= 5), "unfair shares: {shares:?}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    b.signal("TERM");
    assert!(b.exited().await.success());
    assert!(!games.is_empty());

    let finished = games.join_all().await;
    let errors: usize = finished.iter().map(|g| g.errors).sum();
    assert_eq!(errors, 0, "players saw errors");
    watched.await.unwrap();
    assert_paid_once(&db, &finished).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn battles_of_a_killed_server_continue_on_the_others() {
    let (db, url) = database().await;
    let a = Process::start(&free_addr(), &url, true).await;
    let b = Process::start(&free_addr(), &url, true).await;
    // Until A forwards to B.
    tokio::time::sleep(BEAT * 2).await;
    let clients = battles(&a, 30).await;
    assert!(shares(&clients, &[&a, &b])[1] >= 5);
    let games = play(&clients);
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(b);
    let finished = games.join_all().await;
    assert!(
        finished.iter().any(|g| g.errors > 0),
        "the kill came too late to matter"
    );
    assert_paid_once(&db, &finished).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn frozen_server_wakes_up_without_undoing_anything() {
    let (db, url) = database().await;
    let a = Process::start(&free_addr(), &url, true).await;
    let b = Process::start(&free_addr(), &url, true).await;
    // Until A forwards to B.
    tokio::time::sleep(BEAT * 2).await;
    let clients = battles(&a, 30).await;
    let games = play(&clients);
    tokio::time::sleep(Duration::from_millis(300)).await;
    b.signal("STOP");
    tokio::time::sleep(Duration::from_secs(8)).await;
    b.signal("CONT");
    let finished = games.join_all().await;
    assert!(
        finished.iter().any(|g| g.errors > 0),
        "the freeze came too late to matter"
    );
    assert_paid_once(&db, &finished).await;

    // Both servers show the same end of every battle.
    for client in &clients {
        let (mut via_a, mut via_b) = (client.clone(), client.clone());
        let direct = BattleClient::connect(&b.addr, &client.subject)
            .await
            .unwrap();
        via_b.clone_from(&direct);
        via_b.battle_id = client.battle_id;
        let (a, b) = (
            via_a.get_state().await.unwrap(),
            via_b.get_state().await.unwrap(),
        );
        assert!(a.winner.is_some());
        assert_eq!(
            (a.tick, a.winner, a.entities),
            (b.tick, b.winner, b.entities)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn players_on_different_servers_share_battles_and_zones() {
    let (_db, url) = database().await;
    let a = Process::start(&free_addr(), &url, true).await;
    let b = Process::start(&free_addr(), &url, true).await;
    let connect =
        async |server: &Process| OverworldServiceClient::connect(server.url()).await.unwrap();
    let hakurei_core::world::Coord { x, y } = hakurei_content::SHRINE_CELL;
    let target = Some(Coord { x, y: y - 1 });
    let walk = WalkRequest { target };
    let first = connect(&a).await.walk(walk).await.unwrap().into_inner();
    let there = connect(&b).await.get_location(GetLocationRequest {}).await;
    assert_eq!(there.unwrap().into_inner(), first);

    // Several, so that both servers own some of them.
    for host in battles(&a, 6).await {
        let mut friend = BattleClient::connect(&b.addr, &player("friend"))
            .await
            .unwrap();
        let marisa = hakurei_core::world::MARISA;
        assert_eq!(friend.join_battle(host.battle_id, marisa).await.unwrap(), 1);
        let mut watcher = friend.clone();
        let mut worlds = Box::pin(watcher.subscribe().await.unwrap());
        assert_eq!(next_tick(&mut worlds).await, 0);
        assert!(host.clone().end_turn().await.unwrap());
        assert_eq!(next_tick(&mut worlds).await, 1);
        assert!(friend.end_turn().await.unwrap(), "it is the friend's turn");
    }
}
