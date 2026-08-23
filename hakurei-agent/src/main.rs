//! `hakurei-agent` match-runner binary.
//!
//! Drives `hakurei-server` (the gateway) with policy-backed agents as the player
//! side, collects trajectory telemetry, and emits `report.json` + `report.md`.

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use hakurei_core::world::types::EntityId;

use hakurei_agent::policy::{DecidePolicy, RandomPolicy, ScriptedPolicy};
use hakurei_agent::runner::{MatchConfig, MatchReport, run_match};
use hakurei_agent::critique::{critique, render_findings};

#[derive(Parser, Debug)]
#[command(author, version, about = "AI-agent-driven hakurei critic & playtest")]
struct Cli {
    /// Server address (host:port), no scheme.
    #[arg(long, default_value = "127.0.0.1:50051")]
    addr: String,

    /// Scenario name: skirmish | misty_lake | scarlet_devil_mansion.
    #[arg(long, default_value = "skirmish")]
    scenario: String,

    /// Policy: scripted | random.
    #[arg(long, default_value = "scripted")]
    policy: String,

    /// Number of agent clients to run.
    #[arg(long, default_value_t = 1)]
    agents: u32,

    /// Turn cap per match.
    #[arg(long, default_value_t = 200)]
    turn_cap: u32,

    /// Pacing between an agent's decisions (ms) to mimic the driver loop.
    #[arg(long, default_value_t = 600)]
    pace_ms: u64,

    /// Entity ids this run controls (comma-separated).
    #[arg(long, default_value = "0")]
    ours: String,

    /// Output directory for report.json / report.md.
    #[arg(long, default_value = ".")]
    out: PathBuf,
}

fn build_policy(name: &str) -> Box<dyn DecidePolicy> {
    match name {
        "random" => Box::new(RandomPolicy),
        _ => Box::new(ScriptedPolicy),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let policy: Box<dyn DecidePolicy> = build_policy(&cli.policy);
    let ours: Vec<EntityId> = cli
        .ours
        .split(',')
        .filter_map(|s| s.trim().parse::<u32>().ok())
        .collect();

    let cfg = MatchConfig {
        addr: cli.addr.clone(),
        scenario: cli.scenario.clone(),
        policy_name: cli.policy.clone(),
        agent_count: cli.agents,
        turn_cap: cli.turn_cap,
        pace_ms: cli.pace_ms,
        ours,
    };

    let report: MatchReport = run_match(&cfg, policy.as_ref()).await?;
    let findings = critique(&report, cli.turn_cap);

    let json = report.to_json();
    let md = format!(
        "# hakurei-agent playtest report\n\n\
         - scenario: {}\n- policy: {}\n- agents: {}\n- duration_ms: {}\n\
         - final_tick: {}\n- winner: {:?}\n- ai_commands: {} (accepted {}, denied {})\n\n\
         ## Findings\n```\n{}\n```\n",
        report.scenario,
        report.policy,
        report.agent_count,
        report.duration_ms,
        report.final_tick,
        report.winner,
        report.ai_commands,
        report.ai_accepted,
        report.ai_denied,
        render_findings(&findings)
    );

    let json_path = cli.out.join("report.json");
    let md_path = cli.out.join("report.md");
    std::fs::write(&json_path, &json)?;
    std::fs::write(&md_path, &md)?;
    println!("wrote {} and {}", json_path.display(), md_path.display());
    println!("{}", render_findings(&findings));
    Ok(())
}
