//! Errands: what people ask for each day, done once by each player.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use hakurei_content::{ERRANDS_A_DAY, errands_on, find_errand};
use hakurei_gameserver::pg::Pool;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::errands::{ErrandStore, Finished, day};
use hakurei_server::world::contest_service_server::ContestService;
use hakurei_server::world::errand_service_server::ErrandService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::{
    DoErrandRequest, Errands, Feature, GetContestsRequest, GetErrandsRequest, GetProfileRequest,
    LookAroundRequest, SupportRequest,
};
use tonic::Code;

async fn pool() -> Pool {
    let pool = hakurei_server::db::connect().await.unwrap();
    pool.expect("DATABASE_URL is not set")
}

/// Somebody at the shrine, and their number.
async fn arrive(server: &ServerState) -> (String, i64) {
    let subject = player("e");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let me = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(me).await.unwrap();
    (subject, me.into_inner().number as i64)
}

async fn give(pool: &Pool, subject: &str, item: &str, count: i64) {
    sqlx::query("INSERT INTO inventory (subject, item_id, qty) VALUES ($1, $2, $3)")
        .bind(subject)
        .bind(item)
        .bind(count)
        .execute(pool)
        .await
        .unwrap();
}

/// Whether an errand is taken, and whether it is done.
fn state(errands: &Errands, id: &str) -> (bool, bool) {
    let view = errands.errands.iter().find(|view| view.errand == id);
    let view = view.expect("somebody asks for it");
    (view.taken, view.done)
}

/// A day whose errands include this one.
fn day_with(id: &str) -> i64 {
    let errand = find_errand(id).unwrap();
    let mut days = 900..;
    days.find(|day| errands_on(*day).any(|e| e == errand))
        .unwrap()
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn somebody_gets_what_they_asked_for() {
    let pool = pool().await;
    let server = ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone());
    let (hero, number) = arrive(&server).await;
    // One material is before the offerings in the order of the bag, one after.
    for (id, place, item) in [
        ("reimu_tea", "shrine_reimu", "mansion_tea"),
        ("keine_bamboo", "village_school", "green_bamboo"),
        ("akyuu_lilies", "village_archive", "spider_lily"),
    ] {
        let service = server.errand_service();
        let day = day_with(id);
        let act = async || {
            let done = service.do_on(day, (&hero, number), id).await;
            done.map_err(|e| e.code())
        };
        let bag = async |item: &str| {
            let bag = server.bags.load(&hero).await.unwrap();
            bag.get(item).copied().unwrap_or(0)
        };
        let before = bag("offering").await;
        let away = act().await;
        assert_eq!(away, Err(Code::FailedPrecondition), "far away");
        walk_to(&server, &hero, place).await;
        give(&pool, &hero, item, 2).await;
        assert_eq!(act().await, Err(Code::FailedPrecondition), "too few");
        assert_eq!((bag(item).await, bag("offering").await), (2, before));

        sqlx::query("UPDATE inventory SET qty = 7 WHERE subject = $1 AND item_id = $2")
            .bind(&hero)
            .bind(item)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(state(&act().await.unwrap(), id), (false, true));
        assert_eq!((bag(item).await, bag("offering").await), (4, before + 25));
        assert_eq!(act().await, Err(Code::FailedPrecondition), "only once");
        assert_eq!((bag(item).await, bag("offering").await), (4, before + 25));
        let nobody = service.do_on(day + 1, (&hero, number), id).await;
        assert_eq!(nobody.unwrap_err().code(), Code::NotFound);
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_message_is_carried_from_one_to_the_other() {
    let pool = pool().await;
    let server = ServerState::new(Some(pool), Duration::ZERO, Cluster::alone());
    let (hero, number) = arrive(&server).await;
    let id = "mokou_to_keine";
    let service = server.errand_service();
    let day = day_with(id);
    let act = async || {
        let done = service.do_on(day, (&hero, number), id).await;
        done.map(|errands| state(&errands, id))
            .map_err(|e| e.code())
    };
    walk_to(&server, &hero, "village_school").await;
    assert_eq!(act().await, Err(Code::FailedPrecondition), "no message yet");
    walk_to(&server, &hero, "bamboo_guide").await;
    assert_eq!(act().await, Ok((true, false)));
    assert_eq!(act().await, Err(Code::FailedPrecondition), "taken before");
    let bag = server.bags.load(&hero).await.unwrap();
    assert_eq!(bag.get("offering"), None);
    walk_to(&server, &hero, "village_school").await;
    assert_eq!(act().await, Ok((false, true)));
    assert_eq!(act().await, Err(Code::FailedPrecondition), "only once");
    let bag = server.bags.load(&hero).await.unwrap();
    assert_eq!(bag["offering"], 15);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn an_errand_in_a_contested_region_earns_faith() {
    let pool = pool().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool.clone()), Duration::ZERO, alone, features);
    let (hero, number) = arrive(&server).await;
    let side = req(
        &hero,
        SupportRequest {
            side: "magicians".into(),
        },
    );
    server.contest_service().support(side).await.unwrap();
    give(&pool, &hero, "lake_ice", 6).await;
    give(&pool, &hero, "mansion_tea", 3).await;
    let earned = async || {
        let contests = req(&hero, GetContestsRequest {});
        let contests = server.contest_service().get_contests(contests).await;
        contests.unwrap().into_inner().earned
    };
    let act = async |day: i64, id: &str| {
        let done = server.errand_service();
        done.do_on(day, (&hero, number), id).await.unwrap();
    };
    walk_to(&server, &hero, "shrine_reimu").await;
    act(day_with("reimu_tea"), "reimu_tea").await;
    assert_eq!(earned().await, 0, "the shrine is neutral");
    let day = day_with("marisa_ice");
    walk_to(&server, &hero, "forest_marisa").await;
    act(day, "marisa_ice").await;
    let faith = earned().await;
    assert!(faith == 2 || faith == 3, "{faith}");
    switches.set(Feature::FactionContests, false);
    act(day + 9, "marisa_ice").await;
    switches.set(Feature::FactionContests, true);
    assert_eq!(earned().await, faith);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn two_clicks_bring_one_reward() {
    let pool = pool().await;
    let server = ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone());
    let (hero, number) = arrive(&server).await;
    give(&pool, &hero, "lake_ice", 6).await;
    let errand = find_errand("marisa_ice").unwrap();
    let store = &server.errands;
    let finish = async || {
        let done = store.finish(1, (&hero, number), errand, None).await;
        done.unwrap()
    };
    let (first, second) = tokio::join!(finish(), finish());
    assert_ne!(first, second);
    assert!([first, second].contains(&Finished::Yes));
    let bag = server.bags.load(&hero).await.unwrap();
    assert_eq!((bag["lake_ice"], bag["offering"]), (3, 25));
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn errands_can_be_switched_off() {
    let pool = pool().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool), Duration::ZERO, alone, features);
    let (subject, _) = arrive(&server).await;
    let read = async || {
        let request = req(&subject, GetErrandsRequest {});
        let errands = server.errand_service().get_errands(request).await;
        errands.map(|r| r.into_inner()).map_err(|e| e.code())
    };
    let today = read().await.unwrap();
    assert_eq!(today.errands.len(), ERRANDS_A_DAY);
    assert!((1..=24 * 60 * 60).contains(&today.seconds_left));
    switches.set(Feature::Errands, false);
    assert_eq!(read().await, Err(Code::FailedPrecondition));
    let errand = today.errands[0].errand.clone();
    let request = req(&subject, DoErrandRequest { errand });
    let done = server.errand_service().do_errand(request).await;
    assert_eq!(done.unwrap_err().code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn without_a_database_nobody_asks_for_anything() {
    let errand = find_errand("reimu_tea").unwrap();
    let store = ErrandStore::default();
    let done = store.finish(1, ("nobody", 1), errand, None);
    assert_eq!(done.await.unwrap(), Finished::NotOpen);
    let server = ServerState::new(None, Duration::ZERO, Cluster::alone());
    let request = req("nobody", GetErrandsRequest {});
    let errands = server.errand_service().get_errands(request).await;
    assert_eq!(errands.unwrap().into_inner(), Errands::default());
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    assert_eq!(day(SystemTime::now()), since.as_secs() as i64 / 86400);
}
