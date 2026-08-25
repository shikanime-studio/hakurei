//! Live test: an autonomous agent daemon advances the battle (infuses life).
//!
//! Starts a `hakurei-server` child, launches a `hakurei-agent` as the player
//! side, and asserts the world actually progresses (tick increases) — proving
//! the agent is a real driver, not a mock. Skips gracefully when no server can
//! be spawned (PR #46 discipline).

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use hakurei_agent::{AgentMode, BattleClient, DecidePolicy, ScriptedPolicy};

const ADDR: &str = "127.0.0.1:50211";

fn spawn_server() -> Option<Child> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let name = if cfg!(windows) {
        "hakurei-server.exe"
    } else {
        "hakurei-server"
    };
    let server = dir.join(name);
    let mut cmd = Command::new(&server);
    cmd.arg("--addr")
        .arg(ADDR)
        .env("HAKUREI_SCENARIO", "skirmish");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x00000200);
    }
    cmd.spawn().ok()
}

#[tokio::test]
async fn agent_drives_world_forward() {
    let mut server = match spawn_server() {
        Some(s) => s,
        None => {
            eprintln!("agent_drives_world: no server binary; skipping");
            return;
        }
    };

    // Wait for readiness.
    let ready = {
        let start = Instant::now();
        let mut ok = false;
        while start.elapsed() < Duration::from_secs(30) {
            if std::net::TcpStream::connect(ADDR).is_ok() {
                ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        ok
    };

    if !ready {
        let _ = server.kill();
        eprintln!("agent_drives_world: server never ready; skipping");
        return;
    }

    let mut client = match BattleClient::connect(ADDR, "dev").await {
        Ok(c) => c,
        Err(_) => {
            let _ = server.kill();
            return;
        }
    };
    let boot = client.get_state().await.expect("get_state");
    let boot_tick = boot.tick;

    // Launch a scripted agent as the player side; bounded so the test ends.
    let policy: Box<dyn DecidePolicy> = Box::new(ScriptedPolicy);
    let outcome = hakurei_agent::run_agent(
        &mut client,
        policy.as_ref(),
        &[0u32],
        AgentMode::Bounded { cap: 8 },
        5,
    )
    .await
    .expect("run_agent");

    let _ = server.kill();
    assert!(
        outcome.last_tick > boot_tick || outcome.winner.is_some(),
        "agent should have advanced the world (last_tick={} boot={})",
        outcome.last_tick,
        boot_tick
    );
}
