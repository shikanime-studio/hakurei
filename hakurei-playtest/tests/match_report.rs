//! A match played over real gRPC produces a finished report.

use hakurei_agent::ScriptedPolicy;
use hakurei_playtest::runner::{MatchConfig, run_match};
use hakurei_server::ServerState;

#[tokio::test]
async fn match_runs_to_a_winner() {
    let server = ServerState::new(None, std::time::Duration::ZERO);
    let (addr, _task) = hakurei_server::serve_ephemeral(&server)
        .await
        .expect("server");
    let cfg = MatchConfig {
        addr: addr.to_string(),
        scenario: "skirmish".into(),
        policy_name: "scripted".into(),
        agent_count: 1,
        turn_cap: 2000,
        pace_ms: 0,
        ours: vec![0, 1],
    };
    let report = run_match(&cfg, &ScriptedPolicy).await.expect("match");
    assert!(report.winner.is_some(), "no winner: {}", report.to_json());
    assert!(report.ai_accepted > 0);
}
