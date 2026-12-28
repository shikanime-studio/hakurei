//! Walking through Gensokyo: positions, exits, company and defeat.

mod common;

use common::*;
use hakurei_content::{SHRINE_CELL, find_zone, land};
use hakurei_core::world::Coord;
use hakurei_server::ServerState;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::{
    EndTurnRequest, GetLocationRequest, GiveUpRequest, Location, LookAroundRequest, ResetRequest,
    SelectCharacterRequest, SubscribeRequest,
};
use tokio_stream::StreamExt;
use tonic::Code;

async fn location(server: &ServerState, subject: &str) -> Location {
    let request = req(subject, GetLocationRequest {});
    let there = server.overworld_service().get_location(request).await;
    there.unwrap().into_inner()
}

fn cell(location: &Location) -> (i32, i32) {
    let cell = location.cell.as_ref().unwrap();
    (cell.x, cell.y)
}

async fn others(server: &ServerState, subject: &str) -> Vec<(u64, (i32, i32))> {
    let request = req(subject, LookAroundRequest {});
    let roster = server.overworld_service().look_around(request).await;
    let others = roster.unwrap().into_inner().others;
    let seen = |o: hakurei_server::world::Occupant| {
        let cell = o.cell.unwrap();
        (o.player.unwrap().number, (cell.x, cell.y))
    };
    others.into_iter().map(seen).collect()
}

/// Cells of the way from the shrine to the lake, a walk apart: inside the
/// shrine, past its border, and at the lake.
fn to_the_lake() -> Vec<(i32, i32)> {
    let lake = find_zone("misty_lake").unwrap().entrance();
    let way = land().path(SHRINE_CELL, lake, 1000).unwrap();
    let ends = way.chunks(16).filter_map(|part| part.last());
    ends.map(|c| (c.x, c.y)).collect()
}

#[tokio::test]
async fn players_walk_on_open_ground_only() {
    let server = server();
    let start = location(&server, "a").await;
    assert_eq!(start.zone_id, "hakurei_shrine");
    let (x, y) = cell(&start);
    assert_eq!((x, y), (SHRINE_CELL.x, SHRINE_CELL.y));

    let gate = walk(&server, "a", (x + 2, y + 2)).await.unwrap();
    assert_eq!(gate.place_id, "shrine_torii", "the gate is one step away");

    let shrine = find_zone("hakurei_shrine").unwrap();
    let hall = shrine.cell((12, 6));
    let far = find_zone("netherworld").unwrap().entrance();
    for blocked in [
        (hall.x, hall.y),
        (far.x, far.y),
        (0, 0),
        (-1, 5),
        (400, 5),
        (i32::MAX, i32::MIN),
    ] {
        let refused = walk(&server, "a", blocked).await.unwrap_err();
        assert_eq!(refused.code(), Code::FailedPrecondition, "{blocked:?}");
    }
    assert_eq!(cell(&location(&server, "a").await), (x + 2, y + 2));
}

#[tokio::test]
async fn regions_join_without_a_gap() {
    let server = server();
    let mut zones = vec!["hakurei_shrine".to_string()];
    for target in to_the_lake() {
        let there = walk(&server, "a", target).await.unwrap();
        assert_eq!(cell(&there), target);
        zones.push(there.zone_id);
    }
    zones.dedup();
    assert_eq!(zones, ["hakurei_shrine", "misty_lake"]);
}

async fn company(server: ServerState) {
    let (a, b) = (player("a"), player("b"));
    // Beside the border, where the two are in different regions.
    let way = to_the_lake();
    let border = way
        .iter()
        .position(|(x, y)| land().zone(Coord::new(*x, *y)).id == "misty_lake")
        .unwrap();
    for target in &way[..border] {
        walk(&server, &a, *target).await.unwrap();
        walk(&server, &b, *target).await.unwrap();
    }
    let number = async |subject: &str| {
        let player = server.accounts.get_or_create(subject).await;
        player.unwrap().number as u64
    };
    let (a_number, b_number) = (number(&a).await, number(&b).await);
    let there = walk(&server, &b, way[border]).await.unwrap();
    assert_ne!(there.zone_id, location(&server, &a).await.zone_id);
    let seen = others(&server, &a).await;
    assert!(seen.contains(&(b_number, way[border])), "{seen:?}");
    assert!(
        seen.iter().all(|(player, _)| *player != a_number),
        "nobody sees double"
    );

    walk_to(&server, &b, "mansion_gate").await;
    assert!(
        others(&server, &a)
            .await
            .iter()
            .all(|(player, _)| *player != b_number)
    );
    assert!(
        others(&server, &b)
            .await
            .iter()
            .all(|(player, _)| *player != a_number)
    );
}

/// Walks of one player that arrive together each start where the last ended:
/// none of them can skip a part of the way.
async fn walks_at_the_same_time(server: ServerState) {
    let a = player("a");
    let far = to_the_lake();
    let far = *far
        .iter()
        .rev()
        .find(|c| c.0.abs_diff(SHRINE_CELL.x) > 8)
        .unwrap();
    let near = (SHRINE_CELL.x, SHRINE_CELL.y);
    let walks = (0..8).map(|i| {
        let (server, a) = (server.clone(), a.clone());
        tokio::spawn(async move {
            let target = if i % 2 == 0 { far } else { near };
            (target, walk(&server, &a, target).await)
        })
    });
    let mut arrived = Vec::new();
    for walk in walks.collect::<Vec<_>>() {
        let (target, there) = walk.await.unwrap();
        if let Ok(there) = there {
            assert_eq!(cell(&there), target);
            arrived.push(there);
        }
    }
    let last = location(&server, &a).await;
    assert!(arrived.contains(&last), "{last:?} is not in {arrived:?}");
}

/// #85: the loser wakes at the shrine, whatever the client says.
async fn defeat(server: ServerState) {
    let a = player("a");
    walk_to(&server, &a, "mansion_hall").await;
    let battle_id = start(&server, &a, REIMU).await;
    // A party that never acts loses to the boss.
    let mut turns = 0;
    while state(&server, battle_id).await.winner.is_none() {
        let end = req(&a, EndTurnRequest { battle_id });
        let _ = server.battle_service().end_turn(end).await;
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        turns += 1;
        assert!(turns < 20_000, "the battle does not end");
    }
    assert!(state(&server, battle_id).await.winner > Some(1), "a defeat");
    let after = location(&server, &a).await;
    assert_eq!(after.zone_id, "hakurei_shrine");
    assert_eq!(after.battle_id, None);
    walk_to(&server, &a, "shrine_reimu").await;
}

/// A player stays with the battle they started, also after a restart, until it
/// ends or they give up.
async fn one_battle_at_a_time(server: impl Fn() -> ServerState) {
    let a = player("a");
    walk_to(&server(), &a, "lake_ice").await;
    let battle_id = start(&server(), &a, REIMU).await;

    let restarted = server();
    let there = location(&restarted, &a).await;
    assert_eq!(there.battle_id, Some(battle_id));
    assert_eq!(there.place_id, "lake_ice");
    let (x, y) = cell(&there);
    let refused = [
        walk(&restarted, &a, (x, y)).await.unwrap_err(),
        walk(&restarted, &a, (x - 1, y)).await.unwrap_err(),
        {
            let class = REIMU;
            let again = SelectCharacterRequest {
                class,
                ..Default::default()
            };
            let lobby = restarted.lobby_service();
            lobby.select_character(req(&a, again)).await.unwrap_err()
        },
    ];
    for refused in refused {
        assert_eq!(refused.code(), Code::FailedPrecondition);
        assert_eq!(refused.message(), "finish your battle first");
    }

    let reset = req(&a, ResetRequest { battle_id });
    let reset = restarted.battle_service().reset(reset).await.unwrap_err();
    assert_eq!(reset.code(), Code::FailedPrecondition, "no second chance");

    let watch = req("friend", SubscribeRequest { battle_id });
    let watch = restarted.battle_service().subscribe(watch).await;
    let mut watch = watch.unwrap().into_inner();
    assert!(watch.next().await.unwrap().is_ok());

    let give_up = || async {
        let there = restarted.overworld_service();
        let there = there.give_up(req(&a, GiveUpRequest {})).await;
        there.unwrap().into_inner()
    };
    let shrine = give_up().await;
    assert_eq!(shrine.zone_id, "hakurei_shrine");
    assert_eq!(shrine.battle_id, None);
    let turn = req(&a, EndTurnRequest { battle_id });
    let turn = restarted.battle_service().end_turn(turn).await.unwrap_err();
    assert_eq!(turn.code(), Code::NotFound, "the battle is over");
    let ends = async { while let Some(Ok(_)) = watch.next().await {} };
    let ends = tokio::time::timeout(std::time::Duration::from_secs(10), ends).await;
    ends.expect("a friend who watches is not left with a dead board");
    walk_to(&restarted, &a, "shrine_reimu").await;
    let there = location(&restarted, &a).await;
    assert_eq!(give_up().await, there, "there is nothing to give up");
}

/// A player who leaves while they start a battle does one or the other.
async fn starting_while_leaving(server: ServerState) {
    for _ in 0..20 {
        let a = player("a");
        walk_to(&server, &a, "lake_ice").await;
        let (x, y) = cell(&location(&server, &a).await);
        // Two steps away, where the encounter is out of reach.
        let away = (-3..=3)
            .flat_map(|dx| (-3..=3).map(move |dy| (x + dx, y + dy)))
            .find(|(x, y)| {
                let cell = Coord::new(*x, *y);
                land().walkable(cell) && land().place_at(cell).is_none()
            });
        let lobby = server.lobby_service();
        let fight = SelectCharacterRequest {
            class: REIMU,
            ..Default::default()
        };
        let (left, fights) = tokio::join!(
            walk(&server, &a, away.unwrap()),
            lobby.select_character(req(&a, fight)),
        );
        assert!(left.is_ok() != fights.is_ok(), "{left:?} {fights:?}");
        let there = location(&server, &a).await;
        assert_eq!(there.battle_id.is_some(), there.place_id == "lake_ice");
    }
}

#[tokio::test]
async fn players_see_each_other() {
    company(server()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn walks_do_not_overlap() {
    walks_at_the_same_time(server()).await;
}

#[tokio::test]
async fn defeated_players_wake_at_the_shrine() {
    defeat(server()).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn the_database_agrees() {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "DATABASE_URL is not set");
    let server = || {
        let alone = hakurei_server::cluster::Cluster::alone();
        ServerState::new(pool.clone(), std::time::Duration::ZERO, alone)
    };
    company(server()).await;
    walks_at_the_same_time(server()).await;
    defeat(server()).await;
    one_battle_at_a_time(server).await;
    starting_while_leaving(server()).await;

    let a = player("a");
    walk_to(&server(), &a, "lake_ice").await;
    let restarted = server();
    assert_eq!(location(&restarted, &a).await.place_id, "lake_ice");
}
