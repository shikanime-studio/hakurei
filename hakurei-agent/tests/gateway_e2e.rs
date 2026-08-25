//! End-to-end test for #101: an external process drives a battle through the
//! gateway's stdin/stdout JSON-RPC, using the shared `hakurei-client`.
//!
//! Boots an ephemeral `hakurei-server` (dev mode, AI driver armed), then runs
//! `gateway::run_gateway` over an in-memory pipe pair. A simple external-style
//! driver loops: read a `get_state` world frame, pick a move toward the first
//! enemy, send `apply`, and `end_turn` when no move is possible — until the
//! battle resolves. This proves the gateway seam lets an outside process join
//! and complete a battle (the #101 acceptance).

use hakurei_agent::command::EntityId;
use hakurei_agent::gateway::run_gateway;
use hakurei_agent::policy::DecidePolicy;
use hakurei_agent::view::WorldView;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

/// Minimal external driver: given a WorldView, return a JSON command string
/// (or None to end the turn). Reuses the agent's own `ScriptedPolicy` (the
/// proven brain `run_agent` uses) and serializes its `Command` into the
/// gateway's JSON protocol. This proves an outside process can drive a real
/// battle to completion through the gateway.
fn decide_json(view: &WorldView, me: EntityId) -> Option<String> {
    use hakurei_agent::policy::ScriptedPolicy;
    let policy = ScriptedPolicy;
    let cmd = policy.decide(view, me);
    match cmd {
        hakurei_agent::command::Command::Move { actor, path } => {
            let path_json: Vec<String> = path
                .iter()
                .map(|c| format!("[{},{}]", c.x, c.y))
                .collect();
            Some(format!(
                "{{\"op\":\"apply\",\"cmd\":{{\"Move\":{{\"actor\":{actor},\"path\":[{path}]}}}}}}",
                actor = actor,
                path = path_json.join(",")
            ))
        }
        hakurei_agent::command::Command::ApplySpellcard {
            caster,
            card_index,
            target,
        } => Some(format!(
            "{{\"op\":\"apply\",\"cmd\":{{\"ApplySpellcard\":{{\"caster\":{caster},\"card_index\":{card_index},\"target\":[{tx},{ty}]}}}}}}",
            caster = caster,
            card_index = card_index,
            tx = target.x,
            ty = target.y
        )),
        hakurei_agent::command::Command::EndTurn => None,
    }
}

#[tokio::test]
async fn external_gateway_driver_completes_battle() {
    // Boot an ephemeral server (in-memory, AI driver armed, instant pace).
    unsafe {
        std::env::remove_var("DATABASE_URL");
        std::env::set_var("HAKUREI_AI_PACE_MS", "0");
    }
    let (addr, _handle) = hakurei_server::bootstrap::serve_ephemeral()
        .await
        .expect("serve_ephemeral");

    // Connect a gateway client to the server with subject "dev" (the seeded
    // player-entity owner) so the gateway can own and drive entity 0.
    let client = hakurei_agent::BattleClient::connect(&addr.to_string(), "dev")
        .await
        .expect("connect as dev");

    // Pipe pair: driver writes requests -> gateway reads; gateway writes
    // responses -> driver reads.
    let (driver_tx, gateway_rx): (DuplexStream, DuplexStream) = tokio::io::duplex(4096);
    let (gateway_tx, driver_rx_raw): (DuplexStream, DuplexStream) = tokio::io::duplex(4096);
    let mut reader = BufReader::new(driver_rx_raw);

    // Run the gateway in the background.
    let gateway_task = tokio::spawn(async move {
        let r = run_gateway(client, gateway_rx, gateway_tx).await;
        if let Err(e) = &r {
            eprintln!("GATEWAY ERROR: {e:#}");
        }
        r
    });

    // Drive as the external process: we control entities 0 and 1 (both
    // "dev"-owned player entities).
    let mut writer = driver_tx;
    let ours: Vec<EntityId> = vec![0, 1];

    // Ask for the first state.
    writer
        .write_all(b"{\"op\":\"get_state\"}\n")
        .await
        .unwrap();
    writer.flush().await.unwrap();

    let mut won = false;
    for _iter in 0..400 {
        // Read one response line (either a get_state world or an apply ack).
        let mut line = String::new();
        let n = reader.read_line(&mut line).await.unwrap();
        if n == 0 {
            break;
        }
        let v: Value = serde_json::from_str(line.trim()).expect("json response");
        // An apply/end_turn ack has no "world" field; skip to next state.
        let world_val = match v.get("world") {
            Some(w) => w,
            None => {
                // Ack line: request fresh state and continue.
                writer
                    .write_all(b"{\"op\":\"get_state\"}\n")
                    .await
                    .unwrap();
                writer.flush().await.unwrap();
                continue;
            }
        };
        let world: WorldView = serde_json::from_value(world_val.clone()).unwrap();
        if world.winner.is_some() {
            won = true;
            break;
        }
        // Only act when it is our turn.
        if ours.contains(&world.active_entity) {
            if let Some(cmd) = decide_json(&world, world.active_entity) {
                writer.write_all(cmd.as_bytes()).await.unwrap();
                writer.write_all(b"\n").await.unwrap();
                writer.flush().await.unwrap();
                // Read the apply ack before sending end_turn so the server
                // hasn't advanced to the next AI turn yet (with 0-pace AI,
                // the turn advances instantly).
                let mut ack = String::new();
                let _ = reader.read_line(&mut ack).await;
            }
            // End our turn (applied or not) to keep the battle flowing.
            // Only when it IS our turn — ending on the AI's turn is rejected.
            writer
                .write_all(b"{\"op\":\"end_turn\"}\n")
                .await
                .unwrap();
            writer.flush().await.unwrap();
            let mut ack = String::new();
            let _ = reader.read_line(&mut ack).await;
        }
        // Re-request fresh state for the next iteration.
        writer
            .write_all(b"{\"op\":\"get_state\"}\n")
            .await
            .unwrap();
        writer.flush().await.unwrap();
    }

    assert!(won, "external gateway driver must complete the battle");
    gateway_task.abort();
}
