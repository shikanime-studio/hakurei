//! Several real servers share one Gensokyo (ADR-0011): one that joins takes
//! over battles, and one that stops, dies or freezes loses none. These tests
//! need a Postgres database: set `DATABASE_URL` and pass `--include-ignored`.

mod common;

use std::time::Duration;

use common::games::{assert_paid_once, battles, database, play};
use common::player;
use common::process::{Process, free_addr};
use hakurei_agent::BattleClient;
use hakurei_client::world::overworld_service_client::OverworldServiceClient;
use hakurei_client::world::{Coord, GetLocationRequest, WalkRequest, World};
use hakurei_server::cluster::{BEAT, owner_of};
use tokio_stream::StreamExt;
use tonic::Status;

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
