//! Materials from duels, and trades between two players.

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
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::trade_service_server::TradeService;
use hakurei_server::world::{
    AgreeTradeRequest, AnswerTradeRequest, AskTradeRequest, CancelTradeRequest, GetBagRequest,
    GetProfileRequest, GetTradeRequest, LookAroundRequest, OfferTradeRequest, Player, Stack,
    TradeView,
};
use tonic::Code;

async fn pool() -> Pool {
    let pool = hakurei_server::db::connect().await.unwrap();
    pool.expect("DATABASE_URL is not set")
}

fn server_on(pool: &Pool) -> ServerState {
    ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone())
}

/// Somebody in the game with these items.
async fn trader(server: &ServerState, pool: &Pool, items: &[(&str, i64)]) -> (String, Player) {
    let subject = player("t");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let me = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(me).await.unwrap();
    for (item, count) in items {
        sqlx::query("INSERT INTO inventory (subject, item_id, qty) VALUES ($1, $2, $3)")
            .bind(&subject)
            .bind(item)
            .bind(count)
            .execute(pool)
            .await
            .unwrap();
    }
    (subject, me.into_inner())
}

fn stack(item: &str, count: u32) -> Stack {
    Stack {
        item: item.into(),
        count,
    }
}

async fn bag(server: &ServerState, subject: &str) -> Vec<Stack> {
    let bag = req(subject, GetBagRequest {});
    let bag = server.trade_service().get_bag(bag).await;
    bag.unwrap().into_inner().items
}

async fn trade(server: &ServerState, subject: &str) -> TradeView {
    let trade = req(subject, GetTradeRequest {});
    let trade = server.trade_service().get_trade(trade).await;
    trade.unwrap().into_inner()
}

async fn ask(server: &ServerState, subject: &str, name: &str) -> Result<(), Code> {
    let request = req(subject, AskTradeRequest { name: name.into() });
    let asked = server.trade_service().ask_trade(request).await;
    asked.map(|_| ()).map_err(|e| e.code())
}

async fn accept(server: &ServerState, subject: &str, from: u64) -> Result<TradeView, Code> {
    let request = AnswerTradeRequest { from, accept: true };
    let answered = server.trade_service();
    let answered = answered.answer_trade(req(subject, request)).await;
    answered.map(|r| r.into_inner()).map_err(|e| e.code())
}

async fn offer(server: &ServerState, subject: &str, items: Vec<Stack>) -> Result<TradeView, Code> {
    let request = req(subject, OfferTradeRequest { items });
    let offered = server.trade_service().offer_trade(request).await;
    offered.map(|r| r.into_inner()).map_err(|e| e.code())
}

async fn agree(server: &ServerState, subject: &str, revision: u64) -> Result<TradeView, Code> {
    let request = req(subject, AgreeTradeRequest { revision });
    let agreed = server.trade_service().agree_trade(request).await;
    agreed.map(|r| r.into_inner()).map_err(|e| e.code())
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn two_players_trade() {
    let pool = pool().await;
    let (here, there) = (server_on(&pool), server_on(&pool));
    let (a, am) = trader(&here, &pool, &[("lake_ice", 5)]).await;
    let (b, bm) = trader(&there, &pool, &[("green_bamboo", 3), ("lake_ice", 1)]).await;
    let (c, cm) = trader(&there, &pool, &[]).await;

    assert_eq!(accept(&there, &b, am.number).await, Err(Code::NotFound));
    ask(&here, &a, &bm.name).await.unwrap();
    ask(&there, &c, &bm.name).await.unwrap();
    assert_eq!(trade(&there, &b).await.asking, [am.clone(), cm.clone()]);
    let begun = accept(&there, &b, am.number).await.unwrap();
    assert_eq!(begun.with, Some(am.clone()));
    assert_eq!(trade(&here, &a).await.with, Some(bm.clone()));
    let two = accept(&there, &b, cm.number).await;
    assert_eq!(two, Err(Code::FailedPrecondition), "one trade at a time");
    let busy = ask(&there, &c, &am.name).await;
    assert_eq!(busy, Err(Code::FailedPrecondition));

    let much = offer(&here, &a, vec![stack("lake_ice", 6)]).await;
    assert_eq!(much, Err(Code::FailedPrecondition));
    let unreal = offer(&here, &a, vec![stack("gold", 1)]).await;
    assert_eq!(unreal, Err(Code::InvalidArgument));
    let seen = offer(&here, &a, vec![stack("lake_ice", 4)]).await.unwrap();
    let now = offer(&there, &b, vec![stack("green_bamboo", 3)]).await;
    let now = now.unwrap();
    assert_eq!(now.theirs, [stack("lake_ice", 4)]);
    let old = agree(&here, &a, seen.revision).await;
    assert_eq!(old, Err(Code::Aborted), "a has not seen the bamboo");
    assert!(agree(&here, &a, now.revision).await.unwrap().agreed);

    // A new offer takes the agreement back.
    let less = offer(&there, &b, vec![stack("green_bamboo", 2)]).await;
    let less = less.unwrap();
    assert!(!less.agreed && !less.they_agreed);
    agree(&there, &b, less.revision).await.unwrap();
    assert_eq!(bag(&here, &a).await, [stack("lake_ice", 5)], "not yet");
    let over = agree(&here, &a, less.revision).await.unwrap();
    assert_eq!(over.with, None);
    let ours = [stack("green_bamboo", 2), stack("lake_ice", 1)];
    assert_eq!(bag(&here, &a).await, ours);
    let theirs = [stack("green_bamboo", 1), stack("lake_ice", 5)];
    assert_eq!(bag(&there, &b).await, theirs);

    // What is gone meanwhile cannot be given.
    let begun = accept(&there, &b, cm.number).await.unwrap();
    assert_eq!(begun.with, Some(cm));
    let last = offer(&there, &b, vec![stack("lake_ice", 5)]).await.unwrap();
    sqlx::query("UPDATE inventory SET qty = 4 WHERE subject = $1 AND item_id = 'lake_ice'")
        .bind(&b)
        .execute(&pool)
        .await
        .unwrap();
    agree(&there, &b, last.revision).await.unwrap();
    let missing = agree(&there, &c, last.revision).await;
    assert_eq!(missing, Err(Code::FailedPrecondition));
    assert_eq!(bag(&there, &c).await, []);
    let cancel = req(&c, CancelTradeRequest {});
    let cancelled = there.trade_service().cancel_trade(cancel).await;
    assert_eq!(cancelled.unwrap().into_inner(), TradeView::default());
    assert_eq!(trade(&there, &b).await.with, None);
}

/// However agreeing, changing and cancelling fall together, nothing is lost or
/// made.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn trades_neither_lose_nor_make_items() {
    let pool = pool().await;
    let server = server_on(&pool);
    for _ in 0..10 {
        let (a, am) = trader(&server, &pool, &[("lake_ice", 3)]).await;
        let (b, bm) = trader(&server, &pool, &[("lake_ice", 3)]).await;
        ask(&server, &a, &bm.name).await.unwrap();
        accept(&server, &b, am.number).await.unwrap();
        let mut doing = tokio::task::JoinSet::new();
        for (i, me) in [&a, &b, &a, &b].into_iter().enumerate() {
            let (server, me) = (server.clone(), me.clone());
            doing.spawn(async move {
                for round in 0..10 {
                    let items = vec![stack("lake_ice", 1 + (i as u32 + round) % 3)];
                    if let Ok(seen) = offer(&server, &me, items).await {
                        let _ = agree(&server, &me, seen.revision).await;
                    }
                    let seen = trade(&server, &me).await;
                    let agreed = agree(&server, &me, seen.revision).await;
                    assert_ne!(agreed.err(), Some(Code::Unavailable));
                }
            });
        }
        while let Some(done) = doing.join_next().await {
            done.unwrap();
        }
        let mut total = 0;
        for subject in [&a, &b] {
            total += bag(&server, subject)
                .await
                .iter()
                .map(|s| s.count)
                .sum::<u32>();
        }
        assert_eq!(total, 6);
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn winners_find_the_material_of_the_region() {
    let pool = pool().await;
    let server = server_on(&pool);
    let (won, _) = trader(&server, &pool, &[]).await;
    let (lost, _) = trader(&server, &pool, &[]).await;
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
    let (mut battle, _) = Battle::new("misty_lake", world, &won, REIMU, kit).unwrap();
    let result = |outcome| BattleOutcome {
        outcome,
        scenario: "misty_lake".into(),
    };
    let results = [
        (won.clone(), result(Outcome::Win)),
        (lost.clone(), result(Outcome::Loss)),
    ];
    let ended = Effect::Ended(results.into());
    let mut db = pool.acquire().await.unwrap();
    rules
        .settle(1, &battle, &ended, Some(&mut db))
        .await
        .unwrap();
    assert_eq!(bag(&server, &won).await, [], "practice gives nothing");
    battle.state.encounter = true;
    rules
        .settle(1, &battle, &ended, Some(&mut db))
        .await
        .unwrap();
    assert_eq!(
        bag(&server, &won).await,
        [stack("lake_ice", 2), stack("offering", 10)]
    );
    assert_eq!(bag(&server, &lost).await, []);
}
