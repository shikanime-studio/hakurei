//! Campaign orchestration: native Rust fan-out (replaces the old bash script).
//!
//! `run_campaign` spawns one `hakurei-server` child per scenario, waits for TCP
//! readiness, runs [`run_match`](crate::runner::run_match) in-process for each,
//! and aggregates the [`MatchReport`]s into a typed [`CampaignReport`] (emitted
//! as `campaign.json` + `campaign.md`).

use std::collections::HashMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use hakurei_agent::DecidePolicy;
use serde::Serialize;

use crate::critique::{Finding, critique, render_findings};
use crate::runner::{MatchConfig, MatchReport, run_match};

/// Default scenarios for a full playtest campaign.
pub const DEFAULT_SCENARIOS: &[&str] = &["skirmish", "misty_lake", "scarlet_devil_mansion"];
/// Base ports assigned round-robin to scenarios.
pub const BASE_PORT: u16 = 50151;

/// A full campaign: one run per scenario plus rolled-up aggregates.
#[derive(Debug, Clone, Serialize)]
pub struct CampaignReport {
    pub policy: String,
    pub turn_cap: u32,
    pub runs: Vec<MatchReport>,
    pub aggregates: CampaignAggregates,
}

/// Cross-run aggregates over the campaign.
#[derive(Debug, Clone, Serialize)]
pub struct CampaignAggregates {
    pub scenarios: u32,
    pub resolved: u32,
    pub wins_by_faction: HashMap<u32, u32>,
    pub avg_action_rate: f64,
    pub avg_final_tick: f64,
    pub findings: Vec<Finding>,
}

impl CampaignReport {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("serialize")
    }

    /// Human-readable campaign summary (markdown).
    pub fn to_markdown(&self) -> String {
        let mut s = format!(
            "# hakurei-playtest campaign report\n\n- policy: {}\n- scenarios: {}\n- resolved: {}\n\
             - avg_action_rate: {:.3}\n- avg_final_tick: {:.1}\n\n",
            self.policy,
            self.aggregates.scenarios,
            self.aggregates.resolved,
            self.aggregates.avg_action_rate,
            self.aggregates.avg_final_tick,
        );
        s.push_str("## Per-scenario\n\n");
        for r in &self.runs {
            s.push_str(&format!(
                "- {}: winner={:?} final_tick={} ai_commands={} (accepted {}, denied {})\n",
                r.scenario, r.winner, r.final_tick, r.ai_commands, r.ai_accepted, r.ai_denied
            ));
        }
        s.push_str("\n## Findings\n```\n");
        s.push_str(&render_findings(&self.aggregates.findings));
        s.push_str("```\n");
        s
    }
}

/// Configuration for a campaign run.
#[derive(Debug, Clone)]
pub struct CampaignConfig {
    pub policy_name: String,
    pub scenarios: Vec<String>,
    pub turn_cap: u32,
    pub pace_ms: u64,
    pub ours: Vec<u32>,
    pub out: PathBuf,
}

/// Resolve the sibling `hakurei-server` executable next to the current binary.
fn server_binary() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("current_exe")?;
    let dir = exe.parent().context("exe has no parent dir")?;
    let name = if cfg!(windows) {
        "hakurei-server.exe"
    } else {
        "hakurei-server"
    };
    Ok(dir.join(name))
}

/// Block until `addr` (host:port) accepts a TCP connection, or time out.
fn wait_for_port(addr: &str, timeout: Duration) -> bool {
    let start = Instant::now();
    let addrs: Vec<_> = match addr.to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return false,
    };
    if addrs.is_empty() {
        return false;
    }
    while start.elapsed() < timeout {
        if let Ok(_) = TcpStream::connect_timeout(&addrs[0], Duration::from_millis(300)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

/// Run a campaign: spawn a server per scenario, run each match, aggregate.
pub async fn run_campaign(cfg: &CampaignConfig, policy: &dyn DecidePolicy) -> Result<CampaignReport> {
    // Pre-flight: reap any stale `hakurei-server` children from previous runs so
    // they don't hold (and mis-serve) the gRPC readiness ports (issue #65
    // campaign infra). Best-effort; ignore failures if nothing is running.
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/IM", "hakurei-server.exe"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let server = server_binary()?;
    let mut children: Vec<Child> = Vec::new();
    let mut runs: Vec<MatchReport> = Vec::new();

    for (i, scenario) in cfg.scenarios.iter().enumerate() {
        let port = BASE_PORT + i as u16;
        let addr = format!("127.0.0.1:{port}");
        // Give each server a unique A2A gateway port so concurrent/lingering
        // servers don't collide on the default 9901 (issue #65 campaign infra:
        // an A2A bind failure used to leave a server half-dead and a 0/200
        // mystery instead of a clear error).
        let a2a_port = 9901 + i as u16;

        // Spawn a dedicated server for this scenario. Detach into its own
        // process group (Windows) and redirect stdio + cwd so the child never
        // holds the agent's handles/working directory open.
        let mut cmd = Command::new(&server);
        cmd.arg("--addr")
            .arg(&addr)
            .env("HAKUREI_SCENARIO", scenario)
            .env("HAKUREI_A2A_ADDR", format!("127.0.0.1:{a2a_port}"))
            // Headless match: disable the per-AI-turn human pacing sleep so
            // battles advance at full speed and converge before the turn cap.
            .env("HAKUREI_AI_PACE_MS", "0")
            // Surface server crashes: write per-scenario stderr to disk so a
            // silently-dead port is diagnosable instead of a 0/200 mystery.
            .stdout(std::process::Stdio::null())
            .stderr(std::fs::File::create(
                std::env::temp_dir().join(format!("hakurei-server-{scenario}.log")),
            )
            .expect("stderr log file"))
            .current_dir(std::env::temp_dir());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x00000200); // CREATE_NEW_PROCESS_GROUP
        }
        let child = cmd
            .spawn()
            .with_context(|| format!("spawn server for {scenario}"))?;
        children.push(child);

        if !wait_for_port(&addr, Duration::from_secs(30)) {
            return Err(anyhow::anyhow!(
                "server for {scenario} never became ready at {addr}"
            ));
        }

        let match_cfg = MatchConfig {
            addr: addr.clone(),
            scenario: scenario.clone(),
            policy_name: cfg.policy_name.clone(),
            agent_count: 1,
            turn_cap: cfg.turn_cap,
            pace_ms: cfg.pace_ms,
            ours: cfg.ours.clone(),
        };

        match run_match(&match_cfg, policy).await {
            Ok(report) => runs.push(report),
            Err(e) => eprintln!("scenario {scenario}: match failed: {e}"),
        }
    }

    // Teardown servers.
    for mut c in children {
        let _ = c.kill();
        let _ = c.wait();
        #[cfg(windows)]
        {
            // Fallback: Child::kill() can silently fail to reap on Windows;
            // use taskkill by PID so campaigns don't leave server zombies.
            let pid = c.id();
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/PID", &pid.to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }

    Ok(aggregate(cfg, runs))
}

/// Roll the per-scenario reports into campaign aggregates.
fn aggregate(cfg: &CampaignConfig, runs: Vec<MatchReport>) -> CampaignReport {
    let scenarios = runs.len() as u32;
    let resolved = runs.iter().filter(|r| r.winner.is_some()).count() as u32;
    let mut wins_by_faction: HashMap<u32, u32> = HashMap::new();
    for r in &runs {
        if let Some(w) = r.winner {
            *wins_by_faction.entry(w).or_insert(0) += 1;
        }
    }
    let avg_action_rate = if scenarios == 0 {
        0.0
    } else {
        runs.iter().map(|r| r.action_rate()).sum::<f64>() / scenarios as f64
    };
    let avg_final_tick = if scenarios == 0 {
        0.0
    } else {
        runs.iter().map(|r| r.final_tick as f64).sum::<f64>() / scenarios as f64
    };

    // Roll up findings across runs (dedup by id, keep Bug over Note).
    let mut findings: Vec<Finding> = Vec::new();
    for r in &runs {
        for f in critique(r, cfg.turn_cap) {
            if let Some(existing) = findings.iter_mut().find(|e| e.id == f.id) {
                if f.severity == crate::critique::Severity::Bug {
                    existing.severity = crate::critique::Severity::Bug;
                    existing.msg = f.msg;
                }
            } else {
                findings.push(f);
            }
        }
    }

    CampaignReport {
        policy: cfg.policy_name.clone(),
        turn_cap: cfg.turn_cap,
        runs,
        aggregates: CampaignAggregates {
            scenarios,
            resolved,
            wins_by_faction,
            avg_action_rate,
            avg_final_tick,
            findings,
        },
    }
}
