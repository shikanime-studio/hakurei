//! The weekly newspaper, and the donation box.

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
use hakurei_server::news::{Issue, this_week};
use hakurei_server::world::news_service_server::NewsService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::{
    DonateRequest, Feature, GetNewspaperRequest, GetProfileRequest, LookAroundRequest, Newspaper,
    Player,
};
use tonic::Code;

async fn pool() -> Pool {
    let pool = hakurei_server::db::connect().await.unwrap();
    pool.expect("DATABASE_URL is not set")
}

fn server_on(pool: &Pool) -> ServerState {
    ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone())
}

/// Somebody at the shrine with this many offerings.
async fn visitor(server: &ServerState, pool: &Pool, offerings: i64) -> (String, Player) {
    let subject = player("n");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let me = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(me).await.unwrap();
    sqlx::query("INSERT INTO inventory (subject, item_id, qty) VALUES ($1, 'offering', $2)")
        .bind(&subject)
        .bind(offerings)
        .execute(pool)
        .await
        .unwrap();
    (subject, me.into_inner())
}

async fn donate(server: &ServerState, subject: &str, offerings: u32) -> Result<u64, Code> {
    let request = req(subject, DonateRequest { offerings });
    let given = server.news_service().donate(request).await;
    given
        .map(|r| r.into_inner().this_week)
        .map_err(|e| e.code())
}

async fn read(server: &ServerState, subject: &str, issue: u32) -> Result<Newspaper, Code> {
    let request = req(subject, GetNewspaperRequest { issue });
    let paper = server.news_service().get_newspaper(request).await;
    paper.map(|r| r.into_inner()).map_err(|e| e.code())
}

/// A week that no other test writes about.
fn far_week() -> i64 {
    let now = std::time::SystemTime::now();
    let since = now.duration_since(std::time::UNIX_EPOCH).unwrap();
    since.as_nanos() as i64
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn the_shrine_takes_what_players_have() {
    let pool = pool().await;
    let server = server_on(&pool);
    let (giver, _) = visitor(&server, &pool, 30).await;
    assert_eq!(donate(&server, &giver, 0).await, Err(Code::InvalidArgument));
    assert_eq!(donate(&server, &giver, 10).await, Ok(10));
    assert_eq!(donate(&server, &giver, 15).await, Ok(25));
    let much = donate(&server, &giver, 6).await;
    assert_eq!(much, Err(Code::FailedPrecondition));
    let left = server.bags.load(&giver).await.unwrap();
    assert_eq!(left["offering"], 5);
    walk_to(&server, &giver, "village_school").await;
    let far = donate(&server, &giver, 1).await;
    assert_eq!(far, Err(Code::FailedPrecondition));
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn an_issue_has_what_happened_in_its_week() {
    let pool = pool().await;
    let server = server_on(&pool);
    let week = far_week();
    let mut givers = Vec::new();
    for offerings in [5, 40, 20, 10] {
        let (subject, me) = visitor(&server, &pool, 100).await;
        let number = me.number as i64;
        let given = server.news.donate(week, (&subject, number), offerings);
        given.await.unwrap();
        givers.push(number);
    }
    let issue = server.news.read(week).await.unwrap();
    let most = [(givers[1], 40), (givers[2], 20), (givers[3], 10)];
    assert_eq!(issue.donors, most);
    assert_eq!(issue.offerings, 75);
    let next = server.news.read(week + 1).await.unwrap();
    assert_eq!(next, Issue::default());
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn duels_are_counted_once_and_the_first_winner_stays() {
    let pool = pool().await;
    let server = server_on(&pool);
    let (a, am) = visitor(&server, &pool, 0).await;
    let (b, bm) = visitor(&server, &pool, 0).await;
    let rules = BattleRules {
        ai_pace: Duration::ZERO,
        sheets: server.sheets.clone(),
        story: server.story.clone(),
        locations: server.locations.clone(),
        features: server.features.clone(),
        scripts: hakurei_script_host::Scripts::default(),
    };
    let world = hakurei_content::find_scenario("misty_lake")
        .build()
        .unwrap();
    let kit = kit_for_tier(REIMU, 1);
    let (mut battle, _) = Battle::new("misty_lake", world, &a, REIMU, kit).unwrap();
    // Other tests win the real one.
    let scenario = player("duel");
    battle.state.scenario = scenario.clone();
    let end = async |battle: &Battle, outcome: Outcome| {
        let result = || BattleOutcome {
            outcome,
            scenario: scenario.clone(),
        };
        let results = [(a.clone(), result()), (b.clone(), result())];
        let mut db = pool.acquire().await.unwrap();
        let ended = Effect::Ended(results.into());
        rules
            .settle(1, battle, &ended, Some(&mut db))
            .await
            .unwrap();
    };
    let count = async || {
        let count: Option<(i64, i64)> =
            sqlx::query_as("SELECT won, lost FROM duel_count WHERE week = $1 AND scenario = $2")
                .bind(this_week())
                .bind(&scenario)
                .fetch_optional(&pool)
                .await
                .unwrap();
        count
    };
    end(&battle, Outcome::Win).await;
    assert_eq!(count().await, None, "practice is no news");
    battle.state.encounter = true;
    end(&battle, Outcome::Loss).await;
    end(&battle, Outcome::Win).await;
    end(&battle, Outcome::Win).await;
    assert_eq!(count().await, Some((2, 1)), "one duel, not one for each");
    let issue = server.news.read(this_week()).await.unwrap();
    let mut first = issue.first_wins.into_iter();
    let first = first.find(|(name, _)| *name == scenario).unwrap();
    assert_eq!(first.1, [am.number as i64, bm.number as i64]);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn only_printed_issues_can_be_read() {
    let pool = pool().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool.clone()), Duration::ZERO, alone, features);
    let (reader, _) = visitor(&server, &pool, 9).await;
    let latest = read(&server, &reader, 0).await.unwrap();
    assert_eq!(i64::from(latest.latest), this_week() - 1);
    assert_eq!(latest.issue, latest.latest);
    let next = read(&server, &reader, latest.latest + 1).await;
    assert_eq!(next, Err(Code::NotFound));
    for feature in [Feature::Newspaper, Feature::Donations] {
        switches.set(feature, false);
    }
    let off = Err(Code::FailedPrecondition);
    assert_eq!(read(&server, &reader, 0).await, off);
    assert_eq!(donate(&server, &reader, 1).await, off.map(|_: Newspaper| 0));
}
