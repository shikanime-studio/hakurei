//! The market: lots that players sell for offerings.

mod common;

use std::time::Duration;

use common::*;
use futures::StreamExt as _;
use hakurei_gameserver::pg::Pool;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_event::Event;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::trade_service_server::TradeService;
use hakurei_server::world::{
    BuyLotRequest, Feature, GetBagRequest, GetMarketRequest, ListenRequest, LookAroundRequest, Lot,
    LotState, MarketView, SellLotRequest, Stack, TakeLotBackRequest,
};
use tonic::Code;

async fn pool() -> Pool {
    let pool = hakurei_server::db::connect().await.unwrap();
    pool.expect("DATABASE_URL is not set")
}

fn server_on(pool: &Pool) -> ServerState {
    ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone())
}

/// Somebody at the shrine with these items.
async fn arrive(server: &ServerState, pool: &Pool, items: &[(&str, i64)]) -> String {
    let subject = player("m");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    for (item, count) in items {
        sqlx::query("INSERT INTO inventory (subject, item_id, qty) VALUES ($1, $2, $3)")
            .bind(&subject)
            .bind(item)
            .bind(count)
            .execute(pool)
            .await
            .unwrap();
    }
    subject
}

/// Somebody in the village with these items.
async fn villager(server: &ServerState, pool: &Pool, items: &[(&str, i64)]) -> String {
    let subject = arrive(server, pool, items).await;
    walk_to(server, &subject, "village_school").await;
    subject
}

async fn bag(server: &ServerState, subject: &str) -> Vec<(String, u32)> {
    let bag = server.bags.load(subject).await.unwrap();
    bag.into_iter().filter(|(_, count)| *count > 0).collect()
}

async fn market(server: &ServerState, subject: &str) -> MarketView {
    let request = req(subject, GetMarketRequest {});
    let market = server.trade_service().get_market(request).await;
    market.unwrap().into_inner()
}

async fn sell(
    server: &ServerState,
    subject: &str,
    item: &str,
    count: u32,
    price: u32,
) -> Result<u64, Code> {
    let items = Some(Stack {
        item: item.into(),
        count,
    });
    let request = req(subject, SellLotRequest { items, price });
    let market = server.trade_service().sell_lot(request).await;
    let own = market.map_err(|e| e.code())?.into_inner().own;
    Ok(own[0].lot.as_ref().unwrap().id)
}

async fn buy(server: &ServerState, subject: &str, id: u64) -> Result<MarketView, Code> {
    let request = req(subject, BuyLotRequest { id });
    let market = server.trade_service().buy_lot(request).await;
    market.map(|r| r.into_inner()).map_err(|e| e.code())
}

async fn take_back(server: &ServerState, subject: &str, id: u64) -> Result<(), Code> {
    let request = req(subject, TakeLotBackRequest { id });
    let market = server.trade_service().take_lot_back(request).await;
    market.map(|_| ()).map_err(|e| e.code())
}

fn find(market: &MarketView, id: u64) -> Option<&Lot> {
    market.lots.iter().find(|lot| lot.id == id)
}

async fn grow_old(pool: &Pool, id: u64) {
    sqlx::query("UPDATE lot SET listed = now() - interval '8 days' WHERE id = $1")
        .bind(id as i64)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_lot_is_sold_to_somebody_on_another_server() {
    let pool = pool().await;
    let (here, there) = (server_on(&pool), server_on(&pool));
    let seller = villager(&here, &pool, &[("lake_ice", 5)]).await;
    let buyer = villager(&there, &pool, &[("offering", 100)]).await;
    let listen = req(&seller, ListenRequest {});
    let events = here.social_service().listen(listen).await;
    let mut events = events.unwrap().into_inner();

    // The price is so low that the lot is among the cheapest.
    let id = sell(&here, &seller, "lake_ice", 4, 2).await.unwrap();
    assert_eq!(bag(&here, &seller).await, [("lake_ice".into(), 1)]);
    let own = market(&here, &seller).await;
    assert_eq!(own.own[0].state(), LotState::Waiting);
    assert_eq!(find(&own, id), None, "nobody buys from themselves");
    assert_eq!(buy(&here, &seller, id).await.unwrap_err(), Code::Aborted);
    let seen = market(&there, &buyer).await;
    let lot = find(&seen, id).unwrap().clone();
    assert_eq!((lot.items.as_ref().unwrap().count, lot.price), (4, 2));

    let after = buy(&there, &buyer, id).await.unwrap();
    assert_eq!(find(&after, id), None);
    let bought = [("lake_ice".into(), 4), ("offering".into(), 98)];
    assert_eq!(bag(&there, &buyer).await, bought);
    let earned = [("lake_ice".into(), 1), ("offering".into(), 1)];
    assert_eq!(bag(&here, &seller).await, earned, "the market keeps one");
    let own = market(&here, &seller).await.own;
    assert_eq!(own[0].state(), LotState::Sold);
    let event = tokio::time::timeout(Duration::from_secs(5), events.next()).await;
    let event = event.unwrap().unwrap().unwrap().event;
    let Some(Event::LotSold(sold)) = event else {
        panic!("{event:?}");
    };
    assert_eq!(sold.lot, Some(lot));

    assert_eq!(buy(&there, &buyer, id).await.unwrap_err(), Code::Aborted);
    assert_eq!(take_back(&here, &seller, id).await, Err(Code::Aborted));
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn only_one_of_many_gets_a_lot() {
    let pool = pool().await;
    let server = server_on(&pool);
    let seller = villager(&server, &pool, &[("spider_lily", 3)]).await;
    let id = sell(&server, &seller, "spider_lily", 3, 40).await.unwrap();
    let mut buyers = Vec::new();
    for _ in 0..6 {
        buyers.push(villager(&server, &pool, &[("offering", 40)]).await);
    }
    // The seller tries to keep it at the same time.
    let tries = buyers.iter().map(|buyer| buy(&server, buyer, id));
    let tries = futures::future::join_all(tries);
    let (tries, kept) = tokio::join!(tries, take_back(&server, &seller, id));
    let bought = tries.iter().filter(|bought| bought.is_ok()).count();
    assert_eq!(bought + usize::from(kept.is_ok()), 1);
    let mut lilies = 0;
    let mut coins = 0;
    for subject in buyers.iter().chain([&seller]) {
        let bag = server.bags.load(subject).await.unwrap();
        lilies += bag.get("spider_lily").copied().unwrap_or(0);
        coins += bag.get("offering").copied().unwrap_or(0);
    }
    assert_eq!(lilies, 3);
    assert_eq!(coins, if kept.is_ok() { 240 } else { 238 });
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn the_market_refuses_what_makes_no_sense() {
    let pool = pool().await;
    let server = server_on(&pool);
    let away = arrive(&server, &pool, &[("lake_ice", 5), ("offering", 50)]).await;
    let far = sell(&server, &away, "lake_ice", 1, 10).await;
    assert_eq!(far, Err(Code::FailedPrecondition), "not in the village");

    let seller = villager(&server, &pool, &[("lake_ice", 5), ("offering", 5)]).await;
    for (item, count, price) in [
        ("offering", 1, 10),
        ("gold", 1, 10),
        ("lake_ice", 0, 10),
        ("lake_ice", 1000, 10),
        ("lake_ice", 1, 1),
    ] {
        let refused = sell(&server, &seller, item, count, price).await;
        assert_eq!(refused, Err(Code::InvalidArgument), "{count} {item}");
        // Nobody asks for more than one thing a second for long.
        tokio::time::sleep(Duration::from_millis(1100)).await;
    }
    let much = sell(&server, &seller, "lake_ice", 6, 10).await;
    assert_eq!(much, Err(Code::FailedPrecondition));
    let id = sell(&server, &seller, "lake_ice", 5, 60).await.unwrap();
    assert_eq!(
        buy(&server, &away, id).await.unwrap_err(),
        Code::FailedPrecondition
    );

    let poor = villager(&server, &pool, &[("offering", 59)]).await;
    let refused = buy(&server, &poor, id).await.unwrap_err();
    assert_eq!(refused, Code::FailedPrecondition);
    assert_eq!(bag(&server, &poor).await, [("offering".into(), 59)]);
    let own = market(&server, &seller).await.own;
    assert_eq!(own[0].state(), LotState::Waiting, "still for sale");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn old_lots_wait_for_their_seller() {
    let pool = pool().await;
    let server = server_on(&pool);
    let seller = villager(&server, &pool, &[("mansion_tea", 20)]).await;
    let buyer = villager(&server, &pool, &[("offering", 100)]).await;
    let id = sell(&server, &seller, "mansion_tea", 9, 2).await.unwrap();
    assert!(find(&market(&server, &buyer).await, id).is_some());
    grow_old(&pool, id).await;
    assert_eq!(find(&market(&server, &buyer).await, id), None);
    assert_eq!(buy(&server, &buyer, id).await.unwrap_err(), Code::Aborted);
    let own = market(&server, &seller).await.own;
    assert_eq!(own[0].state(), LotState::Expired);
    let theirs = take_back(&server, &buyer, id).await;
    assert_eq!(theirs, Err(Code::Aborted), "not theirs");
    take_back(&server, &seller, id).await.unwrap();
    assert_eq!(bag(&server, &seller).await, [("mansion_tea".into(), 20)]);

    // Ten lots at once, however fast they come.
    let number: i64 = sqlx::query_scalar("SELECT number FROM account WHERE subject = $1")
        .bind(&seller)
        .fetch_one(&pool)
        .await
        .unwrap();
    let many = (0..14).map(|_| server.market.sell(number, "mansion_tea", 1, 900));
    let many = futures::future::join_all(many).await;
    assert_eq!(many.iter().filter(|sold| sold.is_ok()).count(), 10);
    assert_eq!(bag(&server, &seller).await, [("mansion_tea".into(), 10)]);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_closed_market_gives_everything_back() {
    let pool = pool().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool.clone()), Duration::ZERO, alone, features);
    let seller = villager(&server, &pool, &[("green_bamboo", 2)]).await;
    let buyer = villager(&server, &pool, &[("offering", 100)]).await;
    let id = sell(&server, &seller, "green_bamboo", 1, 5).await.unwrap();
    switches.set(Feature::Market, false);
    let new = sell(&server, &seller, "green_bamboo", 1, 5).await;
    assert_eq!(new, Err(Code::FailedPrecondition));
    let bought = buy(&server, &buyer, id).await.unwrap_err();
    assert_eq!(bought, Code::FailedPrecondition);
    take_back(&server, &seller, id).await.unwrap();
    assert_eq!(bag(&server, &seller).await, [("green_bamboo".into(), 2)]);
}

#[tokio::test]
async fn without_a_database_there_is_no_market() {
    let server = server();
    let subject = player("m");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    assert_eq!(market(&server, &subject).await, MarketView::default());
    let bag = req(&subject, GetBagRequest {});
    let bag = server.trade_service().get_bag(bag).await.unwrap();
    assert!(bag.into_inner().items.is_empty());
}
