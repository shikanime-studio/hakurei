//! Two players finish one battle together over real gRPC (#72), and both are
//! paid for it exactly once (#79).

mod common;

use common::{MARISA, REIMU, server};
use hakurei_agent::{AgentMode, BattleClient, ScriptedPolicy, run_agent};
use hakurei_core::progression::{Outcome, grant_for};
use hakurei_server::serve_ephemeral;

#[tokio::test]
async fn two_players_finish_one_battle() {
    let server = server();
    let (addr, _task) = serve_ephemeral(&server).await.expect("server");
    let addr = addr.to_string();

    let mut a = BattleClient::connect(&addr, "player-a").await.unwrap();
    let mut b = BattleClient::connect(&addr, "player-b").await.unwrap();
    let reimu = a.start_battle(REIMU).await.unwrap();
    let marisa = b.join_battle(a.battle_id, MARISA).await.unwrap();

    let mode = AgentMode::Bounded { cap: 2000 };
    let (ours_a, ours_b) = ([reimu], [marisa]);
    let (a, b) = tokio::join!(
        run_agent(&mut a, &ScriptedPolicy, &ours_a, mode, 0),
        run_agent(&mut b, &ScriptedPolicy, &ours_b, mode, 0),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert!(a.accepted > 0 && b.accepted > 0, "both players acted");
    let winner = a.winner.expect("battle resolved");
    assert_eq!(b.winner, Some(winner));

    let outcome = if winner <= 1 {
        Outcome::Win
    } else {
        Outcome::Loss
    };
    for subject in ["player-a", "player-b"] {
        let sheet = server.sheets.load(subject).await.unwrap();
        assert_eq!(sheet.xp, grant_for(outcome, 0), "{subject}");
        assert_eq!(sheet.plays["skirmish"], 1);
    }
}
