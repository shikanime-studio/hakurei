//! Smoke test: connect to a running server, skip gracefully if none.
//!
//! Mirrors the PR #46 skip discipline used by critic.rs / playtest.rs /
//! e2e_battle.rs: when `HAKUREI_TEST_ADDR` points at no reachable server the
//! test passes (prints a skip note) instead of panicking.

use hakurei_agent::BattleClient;

#[tokio::test]
async fn agent_client_connects_or_skips() {
    let addr = std::env::var("HAKUREI_TEST_ADDR")
        .unwrap_or_else(|_| "http://127.0.0.1:50051".into());
    match BattleClient::connect(&addr, "dev").await {
        Ok(mut c) => {
            // A reachable server: get_state must return a well-formed world.
            let w = c.get_state().await.expect("get_state RPC");
            assert!(w.width > 0 && w.height > 0, "world has dimensions");
            assert!(!w.entities.is_empty(), "world has entities");
        }
        Err(_) => {
            eprintln!("agent smoke: no server at {addr}; skipping");
        }
    }
}
