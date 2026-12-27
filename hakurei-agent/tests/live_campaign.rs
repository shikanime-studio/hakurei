//! Real-gRPC regression test for #110: a live campaign driven through the
//! Subscribe bridge must resolve end-to-end (not false-stall at tick 1-4).
//!
//! Boots a hakurei-server in-process, drives both characters of the player side
//! (0=Reimu, 1=Marisa) with a random policy through the agent loop, and asserts
//! that the battle ends, with a winner or in a draw.

use hakurei_agent::policy::RandomPolicy;
use hakurei_agent::{AgentMode, BattleClient, run_agent};

#[tokio::test]
async fn live_campaign_resolves_through_subscribe_bridge() {
    // Without a database, and with enemies that act at once.
    let server = hakurei_server::ServerState::new(None, std::time::Duration::ZERO);
    let (addr, _task) = hakurei_server::serve_ephemeral(&server)
        .await
        .expect("server");
    let mut client = BattleClient::connect(&addr.to_string(), "dev")
        .await
        .expect("connect");
    client.start_battle(0).await.expect("battle starts");

    let policy = RandomPolicy;
    // Drive both player entities so neither is orphaned; the battle resolves
    // when every entity's turn is played. Bounded so the test is time-bounded.
    let outcome = run_agent(
        &mut client,
        &policy,
        &[0, 1],
        AgentMode::Bounded { cap: 400 },
        0,
    )
    .await
    .expect("agent run");

    assert!(
        outcome.winner.is_some() || outcome.draw,
        "live campaign did not resolve (last_tick={}, accepted={}, denied={}) — #110 false-stall regression",
        outcome.last_tick,
        outcome.accepted,
        outcome.denied
    );
    assert!(
        outcome.accepted > 0,
        "agent issued no accepted command through the live bridge"
    );
}
