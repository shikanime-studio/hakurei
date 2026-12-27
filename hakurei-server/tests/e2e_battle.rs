//! The thin client's data path over real gRPC (ADR-0007): subscribe, act, see
//! the result on the stream, play again.

mod common;

use std::time::Duration;

use common::{REIMU, server};
use hakurei_server::serve_ephemeral;
use hakurei_server::world::battle_service_client::BattleServiceClient;
use hakurei_server::world::lobby_service_client::LobbyServiceClient;
use hakurei_server::world::{
    CastRequest, Coord, GetStateRequest, MoveRequest, ResetRequest, SelectCharacterRequest,
    SubscribeRequest, World,
};
use tokio_stream::StreamExt;
use tonic::{Code, Streaming};

async fn next(stream: &mut Streaming<World>) -> World {
    tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("snapshot in time")
        .expect("stream open")
        .expect("snapshot")
}

#[tokio::test]
async fn subscribe_act_and_play_again() {
    let (addr, _task) = serve_ephemeral(&server()).await.expect("server");
    let url = format!("http://{addr}");
    let mut client = BattleServiceClient::connect(url.clone()).await.unwrap();
    let mut lobby = LobbyServiceClient::connect(url).await.unwrap();

    let nowhere = SubscribeRequest { battle_id: 0 };
    let refused = client.subscribe(nowhere).await.unwrap_err();
    assert_eq!(refused.code(), Code::NotFound);

    // Another battle, to show that its changes stay out of our stream.
    let select = SelectCharacterRequest {
        class: REIMU,
        ..Default::default()
    };
    let other = lobby.select_character(select.clone()).await.unwrap();
    let other = other.into_inner().battle_id;
    let battle_id = lobby.select_character(select).await.unwrap();
    let battle_id = battle_id.into_inner().battle_id;

    let mut stream = client
        .subscribe(SubscribeRequest { battle_id })
        .await
        .unwrap()
        .into_inner();
    let first = next(&mut stream).await;
    assert_eq!((first.tick, first.entities.len()), (0, 4));
    let e0 = &first.entities[0];
    assert!(e0.hp > 0 && e0.ap > 0 && e0.mp > 0 && e0.pos.is_some());

    let step = |battle_id, x, y| MoveRequest {
        battle_id,
        actor: 0,
        path: vec![Coord { x, y }],
    };
    let there = client.r#move(step(other, 0, 1)).await.unwrap();
    let here = client.r#move(step(battle_id, 1, 0)).await.unwrap();
    assert!(there.into_inner().accepted && here.into_inner().accepted);

    let moved = next(&mut stream).await;
    assert_eq!(moved.tick, 1);
    assert_eq!(moved.entities[0].pos, Some(Coord { x: 1, y: 0 }));

    let cast = CastRequest {
        battle_id,
        caster: 0,
        card_index: 0,
        target: Some(Coord { x: 2, y: 0 }),
    };
    assert!(
        client
            .cast_spellcard(cast)
            .await
            .unwrap()
            .into_inner()
            .accepted
    );
    assert_eq!(next(&mut stream).await.tick, 2);

    client.reset(ResetRequest { battle_id }).await.unwrap();
    let again = next(&mut stream).await;
    assert_eq!(again.entities, first.entities, "back to the start");
    let state = client.get_state(GetStateRequest { battle_id }).await;
    let state = state.unwrap().into_inner();
    assert_eq!((state.tick, state.winner), (0, None));
    assert_eq!(state.progress.expect("progress").level, 1);
}
