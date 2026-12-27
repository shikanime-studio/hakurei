//! In-process wire test for #182: forged/illegal client commands are
//! rejected server-side and never mutate the authoritative world.
//!
//! Drives gRPC `Move`/`CastSpellcard`/`EndTurn` requests in-process as the
//! battle's own player. The player side acts first, so the world only moves
//! when the test moves it.
//!
//! The sim layer (hakurei-core `sim::step`) is the validator: commands carry
//! no client-supplied AP/MP/HP values, so every resource/target check runs
//! against authoritative state. This test proves the rejection reaches the
//! wire (`accepted: false` / `PermissionDenied`) and that each rejection
//! leaves the snapshot byte-identical.

mod common;

use common::{REIMU, req, server, start};
use hakurei_server::ServerState;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::{CastRequest, Coord, EndTurnRequest, MoveRequest};
use tonic::Request;

/// One player's battle.
struct Duel {
    server: ServerState,
    battle_id: u64,
}

impl Duel {
    fn cast(&self, caster: u32, card_index: u32, target: Coord) -> Request<CastRequest> {
        let cast = CastRequest {
            battle_id: self.battle_id,
            caster,
            card_index,
            target: Some(target),
        };
        req("dev", cast)
    }

    fn walk(&self, actor: u32, path: Vec<Coord>) -> Request<MoveRequest> {
        let walk = MoveRequest {
            battle_id: self.battle_id,
            actor,
            path,
        };
        req("dev", walk)
    }

    async fn state(&self) -> hakurei_server::world::World {
        common::state(&self.server, self.battle_id).await
    }
}

/// Snapshot equality for the fields a forged command would tamper with.
fn fingerprint(w: &hakurei_server::world::World) -> (u64, Vec<(u32, i32, i32, u32, u32, u32)>) {
    (
        w.tick,
        w.entities
            .iter()
            .map(|e| {
                let p = e.pos.clone().unwrap();
                (e.id, p.x, p.y, e.hp, e.ap, e.mp)
            })
            .collect(),
    )
}

#[tokio::test]
async fn forged_client_commands_are_rejected_server_side() {
    let server = server();
    let battle_id = start(&server, "dev", REIMU).await;
    let svc = server.battle_service();
    let duel = Duel { server, battle_id };

    let before = duel.state().await;
    let e0 = before
        .entities
        .iter()
        .find(|e| e.id == 0)
        .expect("entity 0 ");
    assert_eq!(before.active_entity, 0, "entity 0 starts the skirmish");
    let fp_before = fingerprint(&before);

    // 1. Forged card index (no such card in the kit) -> rejected.
    let forged = svc
        .cast_spellcard(duel.cast(0, 99, Coord { x: 0, y: 0 }))
        .await
        .expect("cast RPC")
        .into_inner();
    assert!(!forged.accepted, "forged card index must be rejected");
    assert_eq!(
        fingerprint(&duel.state().await),
        fp_before,
        "rejection must not mutate state"
    );

    // 2. Out-of-bounds spellcast target -> rejected (illegal target).
    let oob_target = Coord {
        x: before.width as i32 + 5,
        y: 0,
    };
    let oob = svc
        .cast_spellcard(duel.cast(0, 0, oob_target))
        .await
        .expect("cast RPC")
        .into_inner();
    assert!(!oob.accepted, "out-of-bounds target must be rejected");
    assert_eq!(fingerprint(&duel.state().await), fp_before);

    // 3. Out-of-bounds move destination -> rejected (illegal path).
    let oob_move = svc
        .r#move(duel.walk(
            0,
            vec![Coord {
                x: before.width as i32 + 5,
                y: 0,
            }],
        ))
        .await
        .expect("move RPC")
        .into_inner();
    assert!(!oob_move.accepted, "out-of-bounds move must be rejected");
    assert_eq!(fingerprint(&duel.state().await), fp_before);

    // 4. MP overrun: a path longer than the entity's authoritative MP.
    //    The client cannot spoof MP — the cost is derived server-side from
    //    the path length against the entity's own budget.
    let mp = e0.mp;
    let long_path: Vec<Coord> = (1..=mp + 1)
        .map(|i| Coord {
            x: e0.pos.as_ref().unwrap().x + i as i32,
            y: 0,
        })
        .collect();
    let overrun = svc
        .r#move(duel.walk(0, long_path))
        .await
        .expect("move RPC")
        .into_inner();
    assert!(
        !overrun.accepted,
        "move costing more MP than available must be rejected"
    );
    assert_eq!(fingerprint(&duel.state().await), fp_before);

    // 4b. A path through a cell an ally holds.
    let pos = |id: usize| before.entities[id].pos.unwrap();
    assert_eq!((pos(0).x + 1, pos(0).y + 1), (pos(1).x, pos(1).y));
    let blocked = svc.r#move(duel.walk(0, vec![pos(1)])).await;
    assert!(!blocked.expect("move RPC").into_inner().accepted);
    assert_eq!(fingerprint(&duel.state().await), fp_before);

    // 5. AP overrun: burn card 0's AP cost until the authoritative budget
    //    can no longer pay for it; the next cast is rejected, not tolerated.
    let card0_ap = e0.spellcards[0].ap_cost;
    let mut last_accepted = true;
    for _ in 0..64 {
        let r = svc
            .cast_spellcard(duel.cast(0, 0, e0.pos.clone().unwrap()))
            .await
            .expect("cast RPC")
            .into_inner();
        last_accepted = r.accepted;
        if !r.accepted {
            break;
        }
    }
    assert!(
        !last_accepted,
        "casting beyond the AP budget must eventually be rejected"
    );
    let drained = duel.state().await;
    let e0_now = drained.entities.iter().find(|e| e.id == 0).unwrap();
    assert!(
        e0_now.ap < card0_ap,
        "rejection must coincide with an insufficient authoritative AP ({}/{})",
        e0_now.ap,
        card0_ap
    );
    let fp_drained = fingerprint(&drained);
    let again = svc
        .cast_spellcard(duel.cast(0, 0, e0.pos.clone().unwrap()))
        .await
        .expect("cast RPC")
        .into_inner();
    assert!(
        !again.accepted,
        "repeat cast with insufficient AP stays rejected"
    );
    assert_eq!(
        fingerprint(&duel.state().await),
        fp_drained,
        "rejected casts must not drain AP further"
    );

    // 6. Illegal subject: commanding an AI-owned entity (id 2, the Mountain
    //    Cirno) is denied at the authorization gate (PermissionDenied, not
    //    merely un-accepted). Entity 1 is an ally the player commands
    //    too, so it would pass the gate and fail only on turn order.
    let foreign = svc
        .cast_spellcard(duel.cast(2, 0, Coord { x: 0, y: 0 }))
        .await;
    assert!(
        matches!(foreign, Err(ref s) if s.code() == tonic::Code::PermissionDenied),
        "commanding a non-owned entity must be denied, got {foreign:?}"
    );

    // 7. Not-your-turn: after ending entity 0's turn, entity 1 is active;
    //    a move for entity 0 (still owned by "dev") is rejected by the sim.
    let ended = svc
        .end_turn(req("dev", EndTurnRequest { battle_id }))
        .await
        .expect("end_turn RPC")
        .into_inner();
    assert!(ended.accepted, "owner may end its own active turn");
    let fp_after_end = fingerprint(&duel.state().await);
    assert_ne!(
        fp_after_end.0, fp_before.0,
        "accepted EndTurn advanced the tick"
    );
    let off_turn = svc
        .r#move(duel.walk(
            0,
            vec![Coord {
                x: e0.pos.as_ref().unwrap().x + 1,
                y: 0,
            }],
        ))
        .await
        .expect("move RPC")
        .into_inner();
    assert!(!off_turn.accepted, "acting out of turn must be rejected");
    assert_eq!(fingerprint(&duel.state().await), fp_after_end);
}
