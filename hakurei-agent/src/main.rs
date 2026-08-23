//! `hakurei-agent` binary: AI-agent-driven hakurei critic & playtest.
//!
//! Two subcommands:
//! - `match`    — run one match against a running server, emit `report.json`/`report.md`.
//! - `campaign` — spawn one `hakurei-server` per scenario, run each in-process,
//!   aggregate into a typed `campaign.json`/`campaign.md`. Replaces the old
//!   `scripts/playtest-agent.sh` (everything in Rust now).

use std::path::PathBuf;

use anyhow::Result;
use anyhow::Context;
use clap::{Args, Parser, Subcommand};
use hakurei_core::world::types::EntityId;

use hakurei_agent::policy::{DecidePolicy, RandomPolicy, ScriptedPolicy};
use hakurei_agent::runner::{MatchConfig, MatchReport, run_match};
use hakurei_agent::campaign::{CampaignConfig, run_campaign};
use hakurei_agent::critique::{critique, render_findings};

fn build_policy(name: &str) -> Box<dyn DecidePolicy> {
    match name {
        "random" => Box::new(RandomPolicy),
        _ => Box::new(ScriptedPolicy),
    }
}

fn parse_ours(s: &str) -> Vec<EntityId> {
    s.split(',')
        .filter_map(|x| x.trim().parse::<u32>().ok())
        .collect()
}

#[derive(Parser, Debug)]
#[command(author, version, about = "AI-agent-driven hakurei critic & playtest")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run a single match against a running server.
    Match(MatchArgs),
    /// Run a full campaign: spawn a server per scenario and aggregate reports.
    Campaign(CampaignArgs),
}

#[derive(Args, Debug)]
struct MatchArgs {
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

#[derive(Args, Debug)]
struct CampaignArgs {
    /// Policy: scripted | random.
    #[arg(long, default_value = "scripted")]
    policy: String,
    /// Scenarios (repeatable). Defaults to all three.
    #[arg(long = "scenario")]
    scenarios: Vec<String>,
    /// Turn cap per match.
    #[arg(long, default_value_t = 200)]
    turn_cap: u32,
    /// Pacing between an agent's decisions (ms).
    #[arg(long, default_value_t = 600)]
    pace_ms: u64,
    /// Entity ids each run controls (comma-separated).
    #[arg(long, default_value = "0,1,2,3")]
    ours: String,
    /// Output directory for campaign.json / campaign.md.
    #[arg(long, default_value = ".")]
    out: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Match(a) => run_single(a).await,
        Commands::Campaign(a) => run_campaign_cmd(a).await,
    }
}

async fn run_single(a: MatchArgs) -> Result<()> {
    let policy: Box<dyn DecidePolicy> = build_policy(&a.policy);
    let ours = parse_ours(&a.ours);
    let cfg = MatchConfig {
        addr: a.addr.clone(),
        scenario: a.scenario.clone(),
        policy_name: a.policy.clone(),
        agent_count: a.agents,
        turn_cap: a.turn_cap,
        pace_ms: a.pace_ms,
        ours,
    };
    let report: MatchReport = run_match(&cfg, policy.as_ref()).await?;
    let findings = critique(&report, a.turn_cap);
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
    let out = if a.out.is_absolute() {
        a.out.clone()
    } else {
        // Resolve relative paths against the executable's real directory
        // (a native Windows path). Under MSYS the process CWD is virtualized,
        // so joining against current_dir() yields an unresolvable path.
        std::env::current_exe()
            .context("current_exe")?
            .parent()
            .context("exe parent")?
            .join(&a.out)
    };
    let json_path = out.join("report.json");
    let md_path = out.join("report.md");
    std::fs::create_dir_all(&out)?;
    std::fs::write(&json_path, report.to_json())?;
    std::fs::write(&md_path, &md)?;
    println!("wrote {} and {}", json_path.display(), md_path.display());
    println!("{}", render_findings(&findings));
    Ok(())
}

async fn run_campaign_cmd(a: CampaignArgs) -> Result<()> {
    let policy: Box<dyn DecidePolicy> = build_policy(&a.policy);
    let scenarios = if a.scenarios.is_empty() {
        hakurei_agent::campaign::DEFAULT_SCENARIOS
            .iter()
            .map(|s| s.to_string())
            .collect()
    } else {
        a.scenarios.clone()
    };
    let cfg = CampaignConfig {
        policy_name: a.policy.clone(),
        scenarios,
        turn_cap: a.turn_cap,
        pace_ms: a.pace_ms,
        ours: parse_ours(&a.ours),
        out: a.out.clone(),
    };
    let report = run_campaign(&cfg, policy.as_ref()).await?;
    let out = if a.out.is_absolute() {
        a.out.clone()
    } else {
        std::env::current_exe()
            .context("current_exe")?
            .parent()
            .context("exe parent")?
            .join(&a.out)
    };
    let json_path = out.join("campaign.json");
    let md_path = out.join("campaign.md");
    std::fs::create_dir_all(&out)?;
    std::fs::write(&json_path, report.to_json())?;
    std::fs::write(&md_path, report.to_markdown())?;
    println!(
        "wrote {} and {} ({} scenarios, {} resolved)",
        json_path.display(),
        md_path.display(),
        report.aggregates.scenarios,
        report.aggregates.resolved
    );
    println!("{}", render_findings(&report.aggregates.findings));
    Ok(())
}
