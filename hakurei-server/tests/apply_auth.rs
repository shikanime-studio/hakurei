//! Who may command what (#103, #214), and that the server plays its own side.

mod common;

use common::{REIMU, req, server, start, state};
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::{Coord, EndTurnRequest, MoveRequest, ResetRequest};
use tonic::Code;

#[tokio::test]
async fn only_the_owner_acts_and_the_battle_resolves() {
    let server = server();
    let battle_id = start(&server, "owner", REIMU).await;
    let svc = server.battle_service();
    let step = |actor| MoveRequest {
        actor,
        battle_id,
        path: vec![Coord { x: 1, y: 0 }],
    };
    let end = EndTurnRequest { battle_id };

    let denied = svc.r#move(req("intruder", step(0))).await.unwrap_err();
    assert_eq!(denied.code(), Code::PermissionDenied);
    let denied = svc.end_turn(req("intruder", end)).await.unwrap_err();
    assert_eq!(denied.code(), Code::PermissionDenied);
    let denied = svc.r#move(req("owner", step(2))).await.unwrap_err();
    assert_eq!(
        denied.code(),
        Code::PermissionDenied,
        "entity 2 is an enemy"
    );

    let moved = svc.r#move(req("owner", step(0))).await.unwrap();
    assert!(moved.into_inner().accepted);

    // The owner only ends turns, so every hit comes from the server's side.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let world = state(&server, battle_id).await;
        if world.winner.is_some() {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "battle stalled");
        // Refused while the server's side is acting.
        let _ = svc.end_turn(req("owner", end)).await;
        tokio::task::yield_now().await;
    }
    let after = svc.end_turn(req("owner", end)).await;
    assert!(
        after.map_or(true, |r| !r.into_inner().accepted),
        "nothing happens after the end"
    );

    let reset = ResetRequest { battle_id };
    let denied = svc.reset(req("intruder", reset)).await.unwrap_err();
    assert_eq!(denied.code(), Code::PermissionDenied);
    svc.reset(req("owner", reset)).await.unwrap();
    let again = state(&server, battle_id).await;
    assert_eq!((again.tick, again.winner), (0, None));
}
