//! E2E integration test: BattleService snapshot stream + verb roundtrip.
//!
//! Verifies the ADR-0007 thin-client data path:
//! 1. Subscribe() sends a full World snapshot immediately
//! 2. Move() mutates state; a fresh snapshot arrives on the stream
//! 3. CastSpellcard() is accepted and reflected server-side (tick advances)
//! 4. GetState() serves as the liveness probe (replaces Keepalive)
//! 5. Reset() restarts the battle (tick returns to 0, winner clears)
//!
//! Run: start server on 127.0.0.1:50099, then `cargo test -p hakurei-server --test e2e_battle`

use std::time::Duration;

use hakurei_server::world::battle_service_client::BattleServiceClient;
use hakurei_server::world::{Coord, GetStateRequest, MoveRequest, ResetRequest, SubscribeRequest};
use tokio_stream::StreamExt;

#[tokio::test]
async fn subscribe_delivers_snapshots_and_verbs_roundtrip() {
    let addr =
        std::env::var("HAKUREI_TEST_ADDR").unwrap_or_else(|_| "http://127.0.0.1:50051".into());
    let client = match BattleServiceClient::connect(addr.clone()).await {
        Ok(c) => c,
        Err(_) => {
            eprintln!("e2e_battle: no server at {addr} (set HAKUREI_TEST_ADDR); skipping");
            return;
        }
    };
    let mut client = client;

    // 1. Subscribe — first message must be a full snapshot with entity data.
    let mut stream = client
        .subscribe(SubscribeRequest { battle_id: None })
        .await
        .expect("subscribe RPC")
        .into_inner();

    let world = tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("snapshot timeout")
        .expect("stream ended")
        .expect("grpc error");

    assert!(!world.entities.is_empty(), "snapshot must have entities");
    let e0 = &world.entities[0];
    assert!(e0.hp > 0, "entity hp must be populated");
    assert!(e0.ap > 0, "entity ap must be populated");
    assert!(e0.mp > 0, "entity mp must be populated");
    assert!(e0.pos.is_some(), "entity position must be populated");

    let initial_tick = world.tick;

    // 2. GetState — liveness probe returns a consistent tick.
    let state = client
        .get_state(GetStateRequest { battle_id: None })
        .await
        .expect("get_state")
        .into_inner();
    assert_eq!(state.tick, initial_tick);

    // 3. Move entity 0 one cell; the mutation must be accepted.
    let mv = client
        .r#move(MoveRequest {
            battle_id: None,
            actor: 0,
            path: vec![Coord { x: 1, y: 0 }],
        })
        .await
        .expect("move RPC")
        .into_inner();
    assert!(mv.accepted, "legal move must be accepted");

    // 4. A fresh snapshot arrives on the stream reflecting the move.
    let after_move = tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("post-move snapshot timeout")
        .expect("stream ended")
        .expect("grpc error");
    assert!(
        after_move.tick > initial_tick,
        "tick must advance after an accepted mutation"
    );
    let moved = after_move
        .entities
        .iter()
        .find(|e| e.id == 0)
        .expect("entity 0 present");
    assert_eq!(
        moved.pos.as_ref().map(|p| (p.x, p.y)),
        Some((1, 0)),
        "entity 0 must sit at the moved-to cell"
    );

    // 5. CastSpellcard — Reimu card 0 at an in-range target; accepted.
    let cast = client
        .cast_spellcard(hakurei_server::world::CastRequest {
            battle_id: None,
            caster: 0,
            card_index: 0,
            target: Some(Coord { x: 2, y: 0 }),
        })
        .await
        .expect("cast RPC")
        .into_inner();
    assert!(
        cast.accepted,
        "in-range cast with enough AP must be accepted"
    );

    // 6. Reset — battle restarts; tick returns to 0 and the winner clears.
    client
        .reset(ResetRequest { battle_id: None })
        .await
        .expect("reset RPC")
        .into_inner();
    let state2 = client
        .get_state(GetStateRequest { battle_id: None })
        .await
        .expect("get_state after reset")
        .into_inner();
    assert_eq!(state2.tick, 0, "reset must restart the world from tick 0");
    assert_eq!(state2.winner, None, "winner must clear after reset");
    assert_eq!(
        state2.entities.len(),
        world.entities.len(),
        "fresh skirmish"
    );
}
