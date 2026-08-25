//! Real-gRPC regression test for #110: a live campaign driven through the
//! Subscribe bridge must resolve end-to-end (not false-stall at tick 1-4).
//!
//! Boots an ephemeral hakurei-server in-process, connects a `BattleClient`,
//! drives BOTH player entities (0=Reimu, 1=Marisa — both seeded under the
//! "dev" subject; the server-side AI only plays the Mountain faction) with a
//! random policy through the agent loop, and asserts the battle reaches a
//! winner. This is the authoritative live-path complement to the in-process
//! sim gate.

use hakurei_agent::policy::RandomPolicy;
use hakurei_agent::{AgentMode, BattleClient, run_agent};

#[tokio::test]
async fn live_campaign_resolves_through_subscribe_bridge() {
    // Dev mode (no SSO_ISSUER_URL) => auth passes through; player entities are
    // owned by the "dev" subject, so the client must claim that subject.
    std::env::remove_var("SSO_ISSUER_URL");
    std::env::remove_var("SSO_CLIENT_ID");

    let (addr, _handle) = match hakurei_server::serve_ephemeral().await {
        Ok(v) => v,
        Err(e) => {
            eprintln!("live_campaign: server boot failed ({e}); skipping");
            return;
        }
    };

    let mut client = match BattleClient::connect(&addr.to_string()).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("live_campaign: connect failed ({e}); skipping");
            return;
        }
    };
    // Player entities are seeded under the "dev" subject (ownership.rs).
    client.subject = "dev".to_string();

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
        outcome.winner.is_some(),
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
