//! Making items, and taking them to a duel.

mod common;

use std::time::Duration;

use common::*;
use hakurei_gameserver::pg::Pool;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::trade_service_server::TradeService;
use hakurei_server::world::{
    CraftRequest, Feature, GetBagRequest, LookAroundRequest, SelectCharacterRequest,
};
use tonic::Code;

async fn setup() -> (Pool, ServerState) {
    let pool = hakurei_server::db::connect().await.unwrap();
    let pool = pool.expect("DATABASE_URL is not set");
    let server = ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone());
    (pool, server)
}

/// Somebody with these items.
async fn owner(server: &ServerState, pool: &Pool, items: &[(&str, i64)]) -> String {
    let subject = player("c");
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

async fn bag(server: &ServerState, subject: &str) -> Vec<(String, u32)> {
    let bag = req(subject, GetBagRequest {});
    let bag = server.trade_service().get_bag(bag).await;
    let items = bag.unwrap().into_inner().items;
    items.into_iter().map(|s| (s.item, s.count)).collect()
}

async fn craft(server: &ServerState, subject: &str, item: &str) -> Result<(), Code> {
    let request = req(subject, CraftRequest { item: item.into() });
    let made = server.trade_service().craft(request).await;
    made.map(|_| ()).map_err(|e| e.code())
}

async fn fight(server: &ServerState, subject: &str, item: &str) -> Result<u64, Code> {
    let request = SelectCharacterRequest {
        class: REIMU,
        item: item.into(),
        ..Default::default()
    };
    let lobby = server.lobby_service();
    let started = lobby.select_character(req(subject, request)).await;
    started
        .map(|r| r.into_inner().battle_id)
        .map_err(|e| e.code())
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn players_make_items_where_they_belong() {
    let (pool, server) = setup().await;
    let has = [("green_bamboo", 3), ("spider_lily", 1), ("spirit_petal", 1)];
    let maker = owner(&server, &pool, &has).await;

    let elsewhere = craft(&server, &maker, "mushroom_tonic").await;
    assert_eq!(elsewhere, Err(Code::FailedPrecondition));
    let material = craft(&server, &maker, "lake_ice").await;
    assert_eq!(material, Err(Code::InvalidArgument));
    craft(&server, &maker, "paper_ward").await.unwrap();
    let left = [("green_bamboo".into(), 1), ("paper_ward".into(), 1)];
    assert_eq!(bag(&server, &maker).await, left);
    let short = craft(&server, &maker, "paper_ward").await;
    assert_eq!(short, Err(Code::FailedPrecondition));
    assert_eq!(bag(&server, &maker).await, left, "nothing was taken");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn an_item_helps_in_one_duel() {
    let (pool, server) = setup().await;
    let subject = owner(&server, &pool, &[("paper_ward", 1), ("lake_ice", 1)]).await;
    let nobody = fight(&server, &subject, "paper_ward").await;
    assert_eq!(nobody, Err(Code::FailedPrecondition), "no duel, no loss");
    walk_to(&server, &subject, "forest_clearing").await;
    let material = fight(&server, &subject, "lake_ice").await;
    assert_eq!(material, Err(Code::InvalidArgument));
    let none = fight(&server, &subject, "mushroom_tonic").await;
    assert_eq!(none, Err(Code::FailedPrecondition));

    let id = fight(&server, &subject, "paper_ward").await.unwrap();
    assert_eq!(bag(&server, &subject).await, [("lake_ice".into(), 1)]);
    let world = state(&server, id).await;
    let hp = |class| {
        let entity = world.entities.iter().find(|e| e.class == class);
        entity.unwrap().max_hp
    };
    assert_eq!((hp(REIMU), hp(MARISA)), (110, 100));
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn who_joins_brings_an_item_too() {
    let (pool, server) = setup().await;
    let first = owner(&server, &pool, &[]).await;
    let friend = owner(&server, &pool, &[("kappa_springs", 1)]).await;
    for subject in [&first, &friend] {
        walk_to(&server, subject, "forest_clearing").await;
    }
    let id = fight(&server, &first, "").await.unwrap();
    let join = |item: &str| {
        let request = SelectCharacterRequest {
            class: MARISA,
            battle_id: Some(id),
            item: item.into(),
            ..Default::default()
        };
        let (lobby, request) = (server.lobby_service(), req(&friend, request));
        async move {
            let joined = lobby.select_character(request).await;
            joined.map(|_| ()).map_err(|e| e.code())
        }
    };
    let none = join("paper_ward").await;
    assert_eq!(none, Err(Code::FailedPrecondition));
    let steps = |world: hakurei_server::world::World| {
        let marisa = world.entities.into_iter().find(|e| e.class == MARISA);
        marisa.unwrap().mp
    };
    let before = steps(state(&server, id).await);
    join("kappa_springs").await.unwrap();
    assert_eq!(steps(state(&server, id).await), before + 1);
    assert_eq!(bag(&server, &friend).await, []);
    let again = join("").await;
    assert_eq!(again, Err(Code::FailedPrecondition), "the item stays used");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn nothing_is_lost_while_crafting_is_off() {
    let (pool, _) = setup().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let server = ServerState::with_features(
        Some(pool.clone()),
        Duration::ZERO,
        Cluster::alone(),
        features,
    );
    let has = [("green_bamboo", 2), ("spider_lily", 1), ("spirit_petal", 1)];
    let maker = owner(&server, &pool, &has).await;
    craft(&server, &maker, "paper_ward").await.unwrap();
    walk_to(&server, &maker, "forest_clearing").await;

    switches.set(Feature::Crafting, false);
    let made = craft(&server, &maker, "paper_ward").await;
    assert_eq!(made, Err(Code::FailedPrecondition));
    let brought = fight(&server, &maker, "paper_ward").await;
    assert_eq!(brought, Err(Code::FailedPrecondition));
    assert_eq!(bag(&server, &maker).await, [("paper_ward".into(), 1)]);
    fight(&server, &maker, "").await.unwrap();
}
