//! The shared incident: everybody's duels end it, and whoever helped may feast.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use hakurei_content::{FEAST_OFFERINGS, incident_in};
use hakurei_gameserver::pg::Pool;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::incidents::IncidentStore;
use hakurei_server::news::this_week;
use hakurei_server::world::incident_service_server::IncidentService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::{
    FeastRequest, Feature, GetIncidentRequest, GetProfileRequest, IncidentView, LookAroundRequest,
};
use tonic::Code;

async fn pool() -> Pool {
    let pool = hakurei_server::db::connect().await.unwrap();
    pool.expect("DATABASE_URL is not set")
}

fn server_on(pool: &Pool) -> ServerState {
    ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone())
}

/// Somebody at the shrine, and their number.
async fn arrive(server: &ServerState) -> (String, i64) {
    let subject = player("i");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let me = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(me).await.unwrap();
    (subject, me.into_inner().number as i64)
}

/// A week with an incident that no other test writes about.
fn far_week() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    since.as_nanos() as i64 / 6 * 3 + 2
}

/// Count won duels, as the end of a battle does.
async fn win(pool: &Pool, week: i64, duels: i64) {
    sqlx::query(
        "INSERT INTO duel_count (week, scenario, won) VALUES ($1, 'skirmish', $2) \
         ON CONFLICT (week, scenario) DO UPDATE SET won = duel_count.won + EXCLUDED.won",
    )
    .bind(week)
    .bind(duels)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn everybody_ends_an_incident_together() {
    let pool = pool().await;
    let server = server_on(&pool);
    let (hero, number) = arrive(&server).await;
    let (friend, friend_number) = arrive(&server).await;
    let (idler, idler_number) = arrive(&server).await;
    let week = far_week();
    let course = async || server.incidents.course(week).await.unwrap().unwrap();
    assert_eq!(course().await.goal, 30);
    win(&pool, week - 1, 80).await;
    assert_eq!(course().await.goal, 60);

    let credit = async |week: i64, winners: &[&str]| {
        win(&pool, week, 1).await;
        let mut db = pool.acquire().await.unwrap();
        IncidentStore::credit(&mut db, week, winners).await.unwrap();
    };
    credit(week, &[&hero, &friend]).await;
    win(&pool, week, 57).await;
    credit(week, &[&hero]).await;
    assert_eq!((course().await.won, course().await.over()), (59, false));
    let feast = async |subject: &str, number: i64| {
        let service = server.incident_service();
        let feast = service.feast_of(week, (subject, number)).await;
        feast.map_err(|e| e.code())
    };
    let early = feast(&hero, number).await;
    assert_eq!(early, Err(Code::FailedPrecondition));

    // The one that ends it still counts, and none after it.
    credit(week, &[&hero]).await;
    assert!(course().await.over());
    credit(week, &[&hero, &idler]).await;
    let help = async |number| server.incidents.help(week, number).await.unwrap();
    assert_eq!(help(number).await, (3, false));
    assert_eq!(help(idler_number).await, (0, false));
    let helpers = server.incidents.helpers(week).await.unwrap();
    assert_eq!(helpers, [(number, 3), (friend_number, 1)]);

    walk_to(&server, &hero, "village_school").await;
    let far = feast(&hero, number).await;
    assert_eq!(far, Err(Code::FailedPrecondition));
    walk_to(&server, &hero, "shrine_torii").await;
    assert!(feast(&hero, number).await.unwrap().feasted);
    let again = feast(&hero, number).await;
    assert_eq!(again, Err(Code::FailedPrecondition));
    let lazy = feast(&idler, idler_number).await;
    assert_eq!(lazy, Err(Code::FailedPrecondition));
    let bag = server.bags.load(&hero).await.unwrap();
    assert_eq!(bag["offering"], FEAST_OFFERINGS);
    let bag = server.bags.load(&idler).await.unwrap();
    assert_eq!(bag.get("offering"), None);

    credit(week + 1, &[&hero]).await;
    let quiet = server.incidents.helpers(week + 1).await.unwrap();
    assert_eq!(quiet, [], "nothing happens in that week");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn an_incident_can_be_switched_off() {
    let pool = pool().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool), Duration::ZERO, alone, features);
    let (subject, _) = arrive(&server).await;
    let read = async || {
        let request = req(&subject, GetIncidentRequest {});
        let view = server.incident_service().get_incident(request).await;
        view.map(|r| r.into_inner().incident).map_err(|e| e.code())
    };
    let now = incident_in(this_week()).map_or("", |incident| incident.id);
    assert_eq!(read().await, Ok(now.to_string()));
    switches.set(Feature::SharedIncidents, false);
    assert_eq!(read().await, Err(Code::FailedPrecondition));
    let feast = req(&subject, FeastRequest {});
    let feast = server.incident_service().feast(feast).await;
    assert_eq!(feast.unwrap_err().code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn without_a_database_nothing_happens() {
    let store = IncidentStore::default();
    assert_eq!(store.course(2).await.unwrap(), None);
    let server = ServerState::new(None, Duration::ZERO, Cluster::alone());
    let request = req("nobody", GetIncidentRequest {});
    let view = server.incident_service().get_incident(request).await;
    assert_eq!(view.unwrap().into_inner(), IncidentView::default());
}
