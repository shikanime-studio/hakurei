//! Faction contests: sides, the faith their supporters earn, and festivals.

mod common;

use std::time::Duration;

use common::*;
use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_core::world::sim::kit_for_tier;
use hakurei_gameserver::Game as _;
use hakurei_gameserver::pg::Pool;
use hakurei_server::ServerState;
use hakurei_server::battle::Battle;
use hakurei_server::battles::{BattleRules, Effect};
use hakurei_server::cluster::Cluster;
use hakurei_server::news::this_week;
use hakurei_server::world::contest_service_server::ContestService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::trade_service_server::TradeService;
use hakurei_server::world::{
    Contests, Feature, GetContestsRequest, GetProfileRequest, LookAroundRequest, SellLotRequest,
    Stack, SupportRequest,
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
    let subject = player("f");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let me = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(me).await.unwrap();
    (subject, me.into_inner().number as i64)
}

async fn support(server: &ServerState, subject: &str, side: &str) -> Result<Contests, Code> {
    let request = req(subject, SupportRequest { side: side.into() });
    let contests = server.contest_service().support(request).await;
    contests.map(|r| r.into_inner()).map_err(|e| e.code())
}

async fn read(server: &ServerState, subject: &str) -> Result<Contests, Code> {
    let request = req(subject, GetContestsRequest {});
    let contests = server.contest_service().get_contests(request).await;
    contests.map(|r| r.into_inner()).map_err(|e| e.code())
}

async fn earn(pool: &Pool, week: i64, zone: &str, side: &str, player: i64, faith: i64) {
    sqlx::query("INSERT INTO faith (week, zone, side, player, earned) VALUES ($1, $2, $3, $4, $5)")
        .bind(week)
        .bind(zone)
        .bind(side)
        .bind(player)
        .bind(faith)
        .execute(pool)
        .await
        .unwrap();
}

/// Let the magicians lead the forest in this week. Every test that needs a leader
/// there wants the same one.
async fn lead_the_forest(server: &ServerState, pool: &Pool) {
    let (_, number) = arrive(server).await;
    let last = this_week() - 1;
    earn(pool, last, "forest_of_magic", "magicians", number, 100).await;
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_side_is_chosen_once_a_week() {
    let pool = pool().await;
    let server = server_on(&pool);
    let (fan, number) = arrive(&server).await;
    let before = read(&server, &fan).await.unwrap();
    assert_eq!((before.side.as_str(), before.chosen), ("", false));
    let zones: Vec<_> = before.contests.iter().map(|c| c.zone.as_str()).collect();
    assert_eq!(zones.len(), 2);
    assert!(zones.contains(&"forest_of_magic") && zones.contains(&"youkai_mountain"));
    assert_eq!(support(&server, &fan, "shrine").await, Err(Code::NotFound));

    let chosen = support(&server, &fan, "mountain").await.unwrap();
    assert_eq!((chosen.side.as_str(), chosen.chosen), ("mountain", true));
    let again = support(&server, &fan, "magicians").await;
    assert_eq!(again, Err(Code::FailedPrecondition));
    let left = support(&server, &fan, "").await.unwrap();
    assert_eq!((left.side.as_str(), left.chosen), ("", true));
    let again = support(&server, &fan, "magicians").await;
    assert_eq!(
        again,
        Err(Code::FailedPrecondition),
        "leaving is no way around"
    );

    sqlx::query("UPDATE support SET week = week - 1 WHERE player = $1")
        .bind(number)
        .execute(&pool)
        .await
        .unwrap();
    let next = support(&server, &fan, "magicians").await.unwrap();
    assert_eq!(next.side, "magicians");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn who_earns_more_leads_in_the_next_week() {
    let pool = pool().await;
    let server = server_on(&pool);
    let (_, a) = arrive(&server).await;
    let (_, b) = arrive(&server).await;
    // A week that no other test writes about.
    let week = 1_000_000 + a;
    let forest = "forest_of_magic";
    earn(&pool, week, forest, "magicians", a, 4).await;
    earn(&pool, week, forest, "mountain", a, 3).await;
    let leader = async |week| {
        let leader = server.contests.leader(week, forest).await.unwrap();
        leader.map(|side| side.id)
    };
    assert_eq!(leader(week).await, None, "the week is not over");
    assert_eq!(leader(week + 1).await, Some("magicians"));
    earn(&pool, week, forest, "mountain", b, 1).await;
    assert_eq!(leader(week + 1).await, None, "a tie");
    earn(&pool, week, "youkai_mountain", "mountain", b, 9).await;
    assert_eq!(leader(week + 1).await, None, "every region for itself");
    assert_eq!(server.contests.earned(week, b).await.unwrap(), 10);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn winners_earn_faith_where_it_counts() {
    let pool = pool().await;
    let server = server_on(&pool);
    lead_the_forest(&server, &pool).await;
    let (magician, _) = arrive(&server).await;
    let (tengu, _) = arrive(&server).await;
    let (nobody, _) = arrive(&server).await;
    support(&server, &magician, "magicians").await.unwrap();
    support(&server, &tengu, "mountain").await.unwrap();
    let rules = BattleRules {
        ai_pace: Duration::ZERO,
        sheets: server.sheets.clone(),
        story: server.story.clone(),
        locations: server.locations.clone(),
        features: server.features.clone(),
        scripts: hakurei_script_host::Scripts::default(),
    };
    let end = async |scenario: &str, encounter: bool, outcome: Outcome| {
        let world = hakurei_content::find_scenario("skirmish").build().unwrap();
        let kit = kit_for_tier(REIMU, 1);
        let (mut battle, _) = Battle::new("skirmish", world, &magician, REIMU, kit).unwrap();
        battle.state.scenario = scenario.into();
        battle.state.encounter = encounter;
        let result = || BattleOutcome {
            outcome,
            scenario: scenario.into(),
        };
        let players = [&magician, &tengu, &nobody];
        let results = players.map(|subject| (subject.clone(), result()));
        let mut db = pool.begin().await.unwrap();
        let ended = Effect::Ended(results.into());
        let settled = rules.settle(1, &battle, &ended, Some(&mut db)).await;
        settled.unwrap();
        db.commit().await.unwrap();
    };
    end("skirmish", false, Outcome::Win).await;
    end("skirmish", true, Outcome::Loss).await;
    end("misty_lake", true, Outcome::Win).await;
    assert_eq!(read(&server, &magician).await.unwrap().earned, 0);
    end("skirmish", true, Outcome::Win).await;
    assert_eq!(read(&server, &magician).await.unwrap().earned, 2);
    let behind = read(&server, &tengu).await.unwrap();
    assert_eq!(behind.earned, 3, "the side that is behind earns more");
    end("skirmish", true, Outcome::Win).await;
    assert_eq!(read(&server, &tengu).await.unwrap().earned, 6);
    assert_eq!(read(&server, &nobody).await.unwrap().earned, 0);
    let forest = behind.contests.iter().find(|c| c.zone == "forest_of_magic");
    assert_eq!(forest.unwrap().leader, "magicians");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_festival_has_a_market() {
    let pool = pool().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool.clone()), Duration::ZERO, alone, features);
    lead_the_forest(&server, &pool).await;
    let (seller, number) = arrive(&server).await;
    sqlx::query("INSERT INTO inventory (subject, item_id, qty) VALUES ($1, 'lake_ice', 9)")
        .bind(&seller)
        .execute(&pool)
        .await
        .unwrap();
    let sell = async || {
        let items = Some(Stack {
            item: "lake_ice".into(),
            count: 1,
        });
        let lot = SellLotRequest { items, price: 20 };
        let sold = server.trade_service().sell_lot(req(&seller, lot)).await;
        sold.map(|_| ()).map_err(|e| e.code())
    };
    assert_eq!(sell().await, Err(Code::FailedPrecondition), "the shrine");
    walk_to(&server, &seller, "forest_marisa").await;
    assert_eq!(sell().await, Ok(()));
    support(&server, &seller, "magicians").await.unwrap();
    switches.set(Feature::FactionContests, false);
    assert_eq!(sell().await, Err(Code::FailedPrecondition));
    let off = Err(Code::FailedPrecondition);
    assert_eq!(read(&server, &seller).await, off);
    assert_eq!(support(&server, &seller, "magicians").await, off);
    let left = support(&server, &seller, "").await;
    assert_eq!(left, Ok(Contests::default()), "leaving works, unseen");
    let kept = server.contests.support(number).await.unwrap();
    assert_eq!(kept.side, None);
}
