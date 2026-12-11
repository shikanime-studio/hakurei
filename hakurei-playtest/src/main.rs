//! `hakurei-playtest` binary: run a campaign of agent-driven matches and emit
//! typed reports + `FIND n PASS|BUG` critique.
//!
//! This is the testing/critique harness that *consumes* `hakurei-agent` (the
//! autonomous entity). It is NOT part of the agent — see issue #52.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use hakurei_agent::policy::{DecidePolicy, RandomPolicy, ScriptedPolicy};
use hakurei_playtest::campaign::{run_campaign, CampaignConfig, DEFAULT_SCENARIOS};

#[derive(Parser)]
#[command(
    name = "hakurei-playtest",
    about = "Testing/critique harness for hakurei (drives hakurei-agent)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command_,
}

#[derive(Subcommand)]
enum Command_ {
    /// Run a 3-scenario (or custom) campaign of agent-driven matches.
    Campaign(CampaignArgs),
}

#[derive(Args)]
struct CampaignArgs {
    /// Brain used by the agents: scripted | random.
    #[arg(short = 'b', long, default_value = "scripted")]
    policy: String,

    /// Scenarios to run (space/comma-separated). Defaults to the three shipped.
    #[arg(short = 's', long, value_delimiter = ',')]
    scenarios: Option<Vec<String>>,

    /// Turn cap per match.
    #[arg(long, default_value_t = 200)]
    turn_cap: u32,

    /// Pace between turns in ms.
    #[arg(long, default_value_t = 5)]
    pace_ms: u64,

    /// Entity ids the agents control (comma-separated).
    #[arg(short = 'e', long, default_value = "0,1", value_delimiter = ',')]
    ours: Vec<u32>,

    /// Output directory for campaign.json / campaign.md.
    #[arg(short = 'o', long, default_value = "target/playtest-out")]
    out: PathBuf,
}

fn build_policy(policy: &str) -> Box<dyn DecidePolicy> {
    match policy {
        "random" => Box::new(RandomPolicy),
        _ => Box::new(ScriptedPolicy),
    }
}

async fn run_campaign_cmd(a: CampaignArgs) -> Result<()> {
    let scenarios = a
        .scenarios
        .unwrap_or_else(|| DEFAULT_SCENARIOS.iter().map(|s| s.to_string()).collect());
    // Resolve relative --out against the executable's real directory (a native
    // Windows path), so it works under MSYS (which virtualizes the CWD).
    let out = if a.out.is_absolute() {
        a.out.clone()
    } else {
        std::env::current_exe()
            .context("current_exe")?
            .parent()
            .context("exe parent")?
            .join(&a.out)
    };
    let cfg = CampaignConfig {
        policy_name: a.policy.clone(),
        scenarios,
        turn_cap: a.turn_cap,
        pace_ms: a.pace_ms,
        ours: a.ours,
        out: out.clone(),
    };
    let policy = build_policy(&a.policy);
    let report = run_campaign(&cfg, policy.as_ref()).await?;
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
    println!(
        "{}",
        hakurei_playtest::render_findings(&report.aggregates.findings)
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command_::Campaign(a) => run_campaign_cmd(a).await,
    }
}
