//! In-process authorization test for #103: per-subject command authorization
//! on Apply.
//!
//! Boots a real `WorldServiceImpl` (in-memory, no Postgres) with the AI driver
//! armed, then drives gRPC `Move`/`EndTurn` requests carrying hand-inserted
//! subject extensions (bypassing the OIDC interceptor, which only runs when
//! served via `bootstrap::serve`). This makes foreign-subject rejection
//! observable in-process without standing up a full IdP.
//!
//! Acceptance (issue #103):
//! - Subject A cannot act on B's (or any non-owned) active entity -> permission_denied.
//! - The owner subject succeeds (not denied) on its own entity.
//! - AI-controlled turns are still driven (battle resolves) — subject gating
//!   only touches `Owner::Subject` entities; `Owner::Ai` entities advance via
//!   the driver, never through the subject-checked RPCs.

use hakurei_core::world::Owner;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world_impl::WorldServiceImpl;
use tonic::Request;

/// Build a `MoveRequest` for `actor` carrying `subject` as the authenticated
/// subject extension (mirrors what `Auth::interceptor` inserts in prod).
fn move_req(actor: u32, subject: &str) -> Request<hakurei_server::world::MoveRequest> {
    let mut req = Request::new(hakurei_server::world::MoveRequest {
        battle_id: None,
        actor,
        path: vec![hakurei_server::world::Coord { x: 1, y: 1 }],
    });
    req.extensions_mut().insert(subject.to_string());
    req
}

/// Build an `EndTurnRequest` carrying `subject`.
fn end_turn_req(subject: &str) -> Request<hakurei_server::world::EndTurnRequest> {
    let mut req = Request::new(hakurei_server::world::EndTurnRequest { battle_id: None });
    req.extensions_mut().insert(subject.to_string());
    req
}

#[tokio::test]
async fn foreign_subject_rejected_owner_succeeds_ai_unaffected() {
    // Unset DATABASE_URL so the service runs in-memory (no Postgres needed).
    // `remove_var` is unsafe in edition 2024; this is a test that controls its
    // own env and runs single-threaded for this assertion.
    unsafe {
        std::env::remove_var("DATABASE_URL");
        // Zero AI pacing so the driver plays instantly (headless harness mode).
        std::env::set_var("HAKUREI_AI_PACE_MS", "0");
    }

    let svc = WorldServiceImpl::new().await;
    // Arm the AI driver so the non-player (Mountain) faction plays itself,
    // exactly as in production bootstrap.
    hakurei_server::ai::spawn_ai_driver(svc.actor.clone(), svc.epoch.clone());

    // The seeded skirmish binds Hakurei/Forest entities to `Owner::Subject("dev")`
    // and Mountain entities to `Owner::Ai`. Entity 0 (Reimu) is owned by "dev".

    // 1. Foreign subject ("intruder") cannot move entity 0 -> permission_denied.
    let foreign = svc.r#move(move_req(0, "intruder")).await;
    assert!(
        matches!(foreign, Err(ref s) if s.code() == tonic::Code::PermissionDenied),
        "foreign subject must be denied moving entity 0, got {foreign:?}"
    );

    // 2. Owner subject ("dev") is NOT denied on its own entity (returns Ok).
    let owner = svc.r#move(move_req(0, "dev")).await;
    assert!(
        owner.is_ok(),
        "owner subject must be allowed to act on entity 0, got {owner:?}"
    );

    // 3. Foreign subject cannot end the turn for the active entity.
    let foreign_end = svc.end_turn(end_turn_req("intruder")).await;
    assert!(
        matches!(foreign_end, Err(ref s) if s.code() == tonic::Code::PermissionDenied),
        "foreign subject must be denied ending the turn, got {foreign_end:?}"
    );

    // 4. AI turns still driven: as "dev" we conclude our own turns; the AI
    //    driver must advance the Mountain faction and the battle must resolve
    //    to a winner. We only act when the active entity is "dev"-owned
    //    (mirroring how a real client checks ownership before ending a turn);
    //    when it's the AI's turn we simply yield and let the driver play.
    for _ in 0..400 {
        let snap = svc
            .actor
            .ask(hakurei_core::world::actor::Snapshot)
            .await
            .expect("snapshot");
        if snap.winner.is_some() {
            break;
        }
        // Only end the turn if the current active entity belongs to "dev".
        // `OwnerOf` is the same lookup the server's `owns()` uses.
        if let Ok(Owner::Subject(owner)) = svc
            .actor
            .ask(hakurei_core::world::actor::OwnerOf {
                entity: snap.active_entity,
            })
            .await
        {
            if owner == "dev" {
                let _ = svc.end_turn(end_turn_req("dev")).await;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(8)).await;
    }
    let final_snap = svc
        .actor
        .ask(hakurei_core::world::actor::Snapshot)
        .await
        .expect("snapshot");
    assert!(
        final_snap.winner.is_some(),
        "battle must resolve with AI driving its faction despite subject gating"
    );
}
