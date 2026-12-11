//! Rollback / reconcile substrate tests (#182).
//!
//! Exercises the `WorldActor` rollback ring: rewind to a retained tick,
//! re-simulate the authoritative command log, and reject forged client
//! commands during desync reconcile. Client commands are only ever
//! *validated* against the authoritative log — never applied.

use hakurei_core::world::actor::{
    Apply, NoCheckpoint, Reconcile, ReconcileReport, Rollback, RollbackOutcome, Snapshot,
    WorldActor,
};
use hakurei_core::world::{CIRNO, Command, Coord, FACTION_HAKUREI, FACTION_MOUNTAIN, REIMU, World};
use kameo::actor::Spawn;

fn two_entity_world() -> World {
    let mut w = World::new(10, 10);
    w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(0, 0));
    w.spawn_entity(1, CIRNO, FACTION_MOUNTAIN, Coord::new(5, 5));
    w
}

fn spawn(world: World) -> kameo::actor::ActorRef<WorldActor> {
    WorldActor::spawn((world, Box::new(NoCheckpoint)))
}

async fn apply(actor: &kameo::actor::ActorRef<WorldActor>, command: Command) {
    let _: Vec<hakurei_core::world::Event> = actor.ask(Apply { command }).await.unwrap();
}

/// A rewind restores the exact world state that was live at the target tick
/// and drops every transition applied after it.
#[tokio::test]
async fn rollback_restores_state_at_tick() {
    let actor = spawn(two_entity_world());
    apply(
        &actor,
        Command::Move {
            actor: 0,
            path: vec![Coord::new(1, 0)],
        },
    )
    .await;
    let at_tick_1 = actor.ask(Snapshot).await.unwrap();
    assert_eq!(at_tick_1.tick, 1);

    // A later transition (EndTurn) moves the world past tick 1.
    apply(&actor, Command::EndTurn).await;
    let at_tick_2 = actor.ask(Snapshot).await.unwrap();
    assert_eq!(at_tick_2.tick, 2);
    assert_eq!(at_tick_2.active_entity, 1);

    let outcome: RollbackOutcome = actor.ask(Rollback { to_tick: 1 }).await.unwrap();
    match outcome {
        RollbackOutcome::Reverted(snap) => assert_eq!(snap, at_tick_1),
        other => panic!("expected Reverted, got {other:?}"),
    }
    // The live world now equals the rewound state.
    let live = actor.ask(Snapshot).await.unwrap();
    assert_eq!(live, at_tick_1);
}

/// Rewinding past the retained window reports TooOld with the earliest
/// rewound-able tick; a tick inside the window still reverts.
#[tokio::test]
async fn rollback_beyond_history_reports_too_old() {
    let mut w = two_entity_world();
    // Big MP budget so we can advance the clock with Moves only: EndTurn
    // would arm sudden-death escalation and end the battle long before the
    // ring overflows.
    w.entities.get_mut(&0).unwrap().mp = 1000;
    let actor = spawn(w);
    // 100 accepted back-and-forth Moves: every one advances the tick and
    // overflows the bounded ring.
    for i in 0..100 {
        let cell = if i % 2 == 0 {
            Coord::new(1, 0)
        } else {
            Coord::new(0, 0)
        };
        apply(
            &actor,
            Command::Move {
                actor: 0,
                path: vec![cell],
            },
        )
        .await;
    }
    let live = actor.ask(Snapshot).await.unwrap();
    assert_eq!(live.tick, 100);

    let outcome: RollbackOutcome = actor.ask(Rollback { to_tick: 0 }).await.unwrap();
    match outcome {
        RollbackOutcome::TooOld { oldest } => assert!(oldest > 0, "tick 0 fell out of the window"),
        other => panic!("expected TooOld, got {other:?}"),
    }
    // A tick inside the window still reverts.
    let outcome: RollbackOutcome = actor.ask(Rollback { to_tick: 90 }).await.unwrap();
    assert!(matches!(outcome, RollbackOutcome::Reverted(s) if s.tick == 90));
}

/// After a rewind, re-applying the dropped commands reproduces the exact
/// post-rollback state — the sim is deterministic (ADR-002), so the replay
/// path is trustworthy.
#[tokio::test]
async fn rollback_then_replay_reproduces_state() {
    let actor = spawn(two_entity_world());
    apply(
        &actor,
        Command::Move {
            actor: 0,
            path: vec![Coord::new(1, 0)],
        },
    )
    .await;
    apply(&actor, Command::EndTurn).await;
    let before = actor.ask(Snapshot).await.unwrap();

    actor.ask(Rollback { to_tick: 1 }).await.unwrap();
    apply(&actor, Command::EndTurn).await;
    let after = actor.ask(Snapshot).await.unwrap();
    assert_eq!(
        after, before,
        "replay of the same commands must reproduce state"
    );
}

/// A reconcile whose client list matches the authoritative log reports no
/// forgeries and leaves the authoritative state untouched.
#[tokio::test]
async fn reconcile_clean_client_has_no_rejections() {
    let actor = spawn(two_entity_world());
    apply(
        &actor,
        Command::Move {
            actor: 0,
            path: vec![Coord::new(1, 0)],
        },
    )
    .await;
    apply(&actor, Command::EndTurn).await;
    let live = actor.ask(Snapshot).await.unwrap();

    // Client saw tick 1 and legitimately applied the EndTurn that followed.
    let report: ReconcileReport = actor
        .ask(Reconcile {
            client_tick: 1,
            client_commands: vec![Command::EndTurn],
        })
        .await
        .unwrap();
    assert!(!report.resync_required);
    assert!(
        report.rejected.is_empty(),
        "honest client must have nothing rejected"
    );
    assert_eq!(
        report.authoritative, live,
        "reconcile must not alter the world"
    );
}

/// The acceptance case: a forged command in the client's list is rejected,
/// and the authoritative replay is NOT influenced by it.
#[tokio::test]
async fn reconcile_rejects_forged_client_command() {
    let actor = spawn(two_entity_world());
    apply(
        &actor,
        Command::Move {
            actor: 0,
            path: vec![Coord::new(1, 0)],
        },
    )
    .await;
    apply(&actor, Command::EndTurn).await;
    let live = actor.ask(Snapshot).await.unwrap();

    // Client at tick 1 claims it applied the real EndTurn PLUS a forged
    // teleport of entity 0 (never accepted by the authoritative sim).
    let forged = Command::Move {
        actor: 0,
        path: vec![Coord::new(9, 9)],
    };
    let report: ReconcileReport = actor
        .ask(Reconcile {
            client_tick: 1,
            client_commands: vec![Command::EndTurn, forged],
        })
        .await
        .unwrap();
    assert!(!report.resync_required);
    assert_eq!(
        report.rejected,
        vec![1],
        "only the forged command is rejected"
    );
    assert_eq!(
        report.authoritative, live,
        "forgery must not touch authoritative state"
    );
    let e0 = report
        .authoritative
        .entities
        .iter()
        .find(|e| e.id == 0)
        .unwrap();
    assert_eq!(
        (e0.x, e0.y),
        (1, 0),
        "the forged teleport must not be applied"
    );
}

/// A rejected command never enters the rollback log, so a client cannot
/// launder a forgery into the "authoritative" history by having it rejected
/// first — reconcile still flags it.
#[tokio::test]
async fn rejected_commands_are_not_logged() {
    let actor = spawn(two_entity_world());
    apply(
        &actor,
        Command::Move {
            actor: 0,
            path: vec![Coord::new(1, 0)],
        },
    )
    .await;
    // Illegal (card index out of range): rejected, world unchanged, not logged.
    let illegal = Command::ApplySpellcard {
        caster: 0,
        card_index: 99,
        target: Coord::new(1, 1),
    };
    let events: Vec<hakurei_core::world::Event> = actor
        .ask(Apply {
            command: illegal.clone(),
        })
        .await
        .unwrap();
    assert_eq!(events, vec![hakurei_core::world::Event::Rejected]);

    // Client at tick 0 claims both the legal move and the rejected cast.
    let report: ReconcileReport = actor
        .ask(Reconcile {
            client_tick: 0,
            client_commands: vec![
                Command::Move {
                    actor: 0,
                    path: vec![Coord::new(1, 0)],
                },
                illegal,
            ],
        })
        .await
        .unwrap();
    assert_eq!(
        report.rejected,
        vec![1],
        "the never-accepted command is not in the log"
    );
}

/// A client claiming a tick outside the retained window (or ahead of the
/// authoritative clock) gets resync_required and every command unverifiable.
#[tokio::test]
async fn reconcile_out_of_window_requires_resync() {
    let actor = spawn(two_entity_world());
    apply(&actor, Command::EndTurn).await;

    // Ahead of the clock: impossible tick.
    let report: ReconcileReport = actor
        .ask(Reconcile {
            client_tick: 99,
            client_commands: vec![Command::EndTurn],
        })
        .await
        .unwrap();
    assert!(report.resync_required);
    assert_eq!(report.rejected, vec![0]);

    // Behind the retained window: tick 0 was never recorded (no transition
    // pre-dates the first apply's pre-state at tick 0? it WAS recorded — so
    // use a fresh actor where history is empty and the claim is mid-air).
    let fresh = spawn(two_entity_world());
    let report: ReconcileReport = fresh
        .ask(Reconcile {
            client_tick: 5,
            client_commands: vec![],
        })
        .await
        .unwrap();
    assert!(
        report.resync_required,
        "tick 5 > tick 0 must be unverifiable"
    );
}
