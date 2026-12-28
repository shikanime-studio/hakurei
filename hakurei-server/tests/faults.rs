//! What players keep when something fails (ADR-0017): a database that breaks or
//! vanishes, a server that is cut off, and all servers at once. These tests need
//! a Postgres database: set `DATABASE_URL` and pass `--include-ignored`.

mod common;

use std::time::Duration;

use common::games::{assert_paid_once, battles, database, play};
use common::process::{Process, free_addr};
use common::proxy::Proxy;
use hakurei_client::world::say_request::To;
use hakurei_client::world::social_event::Event;
use hakurei_client::world::social_service_client::SocialServiceClient;
use hakurei_client::world::{ListenRequest, Nearby, SayRequest};
use hakurei_server::cluster::BEAT;
use tonic_health::pb::HealthCheckRequest;
use tonic_health::pb::health_check_response::ServingStatus;
use tonic_health::pb::health_client::HealthClient;

async fn pause(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

/// A client that keeps listening the way the desktop client does hears what is
/// said, on any of the servers.
async fn assert_heard(speaker: &Process, listener: &Process) {
    let heard = async {
        loop {
            let Ok(mut ear) = SocialServiceClient::connect(listener.url()).await else {
                continue;
            };
            let Ok(events) = ear.listen(ListenRequest {}).await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            let mut events = events.into_inner();
            let mut mouth = SocialServiceClient::connect(speaker.url()).await.unwrap();
            let request = SayRequest {
                text: "still there?".into(),
                to: Some(To::Nearby(Nearby {})),
            };
            mouth.say(request).await.unwrap();
            let event = tokio::time::timeout(Duration::from_secs(2), events.message()).await;
            if let Ok(Ok(Some(event))) = event
                && matches!(event.event, Some(Event::Message(_)))
            {
                return;
            }
        }
    };
    let heard = tokio::time::timeout(Duration::from_secs(10), heard).await;
    heard.expect("servers hear each other again");
}

/// Play on two servers while `disturb` happens to their database.
async fn play_through(disturb: impl AsyncFnOnce(&Proxy)) {
    let (db, url) = database().await;
    let (proxy, through) = Proxy::before(&url).await;
    let a = Process::start(&free_addr(), &through, true).await;
    let b = Process::start(&free_addr(), &through, true).await;
    tokio::time::sleep(BEAT * 2).await;
    let clients = battles(&a, 20).await;
    let games = play(&clients);
    tokio::time::sleep(Duration::from_millis(300)).await;
    disturb(&proxy).await;
    proxy.restore();
    let finished = games.join_all().await;
    assert!(
        finished.iter().any(|g| g.errors > 0),
        "the fault came too late to matter"
    );
    assert_paid_once(&db, &finished).await;
    assert_heard(&a, &b).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_database_that_restarts_costs_no_progress() {
    play_through(async |proxy| {
        proxy.cut();
        pause(2).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_database_that_is_away_longer_than_a_lease_costs_no_progress() {
    play_through(async |proxy| {
        proxy.cut();
        pause(8).await;
    })
    .await;
}

/// Nobody closes the connections to a machine that lost its power, so the
/// servers have to notice by themselves.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_database_that_moves_to_another_machine_costs_no_progress() {
    play_through(async |proxy| {
        proxy.silence();
        pause(2).await;
    })
    .await;
}

async fn is_ready(server: &Process) -> bool {
    let channel = tonic::transport::Endpoint::from_shared(server.url()).unwrap();
    let mut health = HealthClient::new(channel.connect_lazy());
    let service = hakurei_gameserver::serve::READY.to_string();
    let answer = health.check(HealthCheckRequest { service }).await.unwrap();
    answer.into_inner().status() == ServingStatus::Serving
}

/// The other servers take its battles over. It asks not to be given any more
/// players, and is back by itself once it reaches the database again.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_server_that_is_cut_off_steps_aside() {
    let (db, url) = database().await;
    let (proxy, through) = Proxy::before(&url).await;
    let a = Process::start(&free_addr(), &url, true).await;
    let b = Process::start(&free_addr(), &through, true).await;
    tokio::time::sleep(BEAT * 2).await;
    assert!(is_ready(&a).await && is_ready(&b).await);
    let clients = battles(&a, 20).await;
    let games = play(&clients);
    tokio::time::sleep(Duration::from_millis(300)).await;
    proxy.silence();
    assert_paid_once(&db, &games.join_all().await).await;
    pause(7).await;
    assert!(is_ready(&a).await && !is_ready(&b).await);
    proxy.restore();
    pause(7).await;
    assert!(is_ready(&b).await, "it is back");
    battles(&b, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn battles_survive_the_death_of_every_server() {
    let (db, url) = database().await;
    let (at_a, at_b) = (free_addr(), free_addr());
    let a = Process::start(&at_a, &url, true).await;
    let b = Process::start(&at_b, &url, true).await;
    tokio::time::sleep(BEAT * 2).await;
    let clients = battles(&a, 20).await;
    let games = play(&clients);
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop((a, b));
    let _a = Process::start(&at_a, &url, true).await;
    let finished = games.join_all().await;
    assert!(finished.iter().any(|g| g.errors > 0));
    assert_paid_once(&db, &finished).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn a_server_waits_for_its_database() {
    let (_db, url) = database().await;
    let (proxy, through) = Proxy::before(&url).await;
    proxy.cut();
    let addr = free_addr();
    let start = tokio::spawn(async move { Process::start(&addr, &through, true).await });
    pause(3).await;
    proxy.restore();
    battles(&start.await.unwrap(), 1).await;
}
