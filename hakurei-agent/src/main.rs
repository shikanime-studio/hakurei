//! `hakurei-agent` binary: launch an autonomous entity against a running world.
//!
//! This binary is the *body+brain* of an agent. It connects to `hakurei-server`
//! and drives one or more entities persistently — infusing life into the world.
//! It is not a test harness; the `hakurei-playtest` crate owns testing/critique.
//!
//! Usage:
//!   hakurei-agent run --addr 127.0.0.1:50051 --entities 0 --brain scripted

use anyhow::Result;
use anyhow::Context;
use std::io::Write;
use clap::{Args, Parser, Subcommand};
use hakurei_agent::command::EntityId;
use hakurei_agent::policy::{DecidePolicy, RandomPolicy, ScriptedPolicy};

#[derive(Parser)]
#[command(name = "hakurei-agent", about = "Autonomous entity-driver for hakurei")]
struct Cli {
    #[command(subcommand)]
    command: Command_,
}

#[derive(Subcommand)]
enum Command_ {
    /// Run an autonomous agent (player/NPC) against a live server.
    Run(RunArgs),
    /// External-agent gateway: bridge stdin/stdout JSON-RPC to the shared
    /// client so an outside process can attach and play (issue #101).
    Gateway(GatewayArgs),
}

#[derive(Args)]
struct GatewayArgs {
    /// Server address (host:port or http://host:port).
    #[arg(short = 'a', long, default_value = "http://127.0.0.1:50051")]
    addr: String,
    /// Subject extension used for auth (default: "dev"; for prod, a user ID
    /// or OIDC sub must be provided so ownership checks succeed).
    #[arg(short = 's', long, default_value = "dev")]
    subject: String,
}
#[derive(Args)]
struct RunArgs {
    /// Server address (host:port or http://host:port).
    #[arg(short = 'a', long, default_value = "http://127.0.0.1:50051")]
    addr: String,
    /// Subject extension used for auth (default: "dev"; for prod, a user ID
    /// or OIDC sub must be provided so ownership checks succeed).
    #[arg(short = 's', long, default_value = "dev")]
    subject: String,
    /// Entity ids this agent controls (comma-separated). e.g. `0,1`.
    #[arg(short = 'e', long, default_value = "0", value_delimiter = ',')]
    entities: Vec<EntityId>,

    /// Brain: scripted | random.
    #[arg(short = 'b', long, default_value = "scripted")]
    brain: String,

    /// Daemon mode: run until the battle ends or the world stalls. The agent
    /// persists as an always-on entity.
    #[arg(long, default_value_t = true)]
    daemon: bool,

    /// (Bounded mode) max number of our own turns before stopping.
    #[arg(long, default_value_t = 256)]
    turn_cap: u32,

    /// Pace between turns in ms (0 = full speed).
    #[arg(long, default_value_t = 5)]
    pace_ms: u64,

    /// Subject extension used for auth (default: "dev"; for prod, a user ID
    /// or OIDC sub must be provided so ownership checks succeed).
    #[arg(short = 's', long, default_value = "dev")]
    subject: String,
}

fn build_policy(brain: &str) -> Result<Box<dyn DecidePolicy>> {
    match brain {
        "random" => Ok(Box::new(RandomPolicy)),
        // LLM brain: configured only from env. Without HAKUREI_AGENT_API_KEY
        // this is a configuration error for an explicitly-requested brain —
        // the AgentPolicy itself would silently fall back to scripted, which
        // would mask the misconfiguration.
        "llm" => {
            let cfg = hakurei_agent::LlmConfig::from_env()
                .map_err(|e| anyhow::anyhow!("llm brain unavailable: {e}"))?;
            let client = hakurei_agent::OpenAiCompatClient::new(cfg)
                .map_err(|e| anyhow::anyhow!("llm brain unavailable: {e}"))?;
            Ok(Box::new(hakurei_agent::AgentPolicy::new(client)))
        }
        _ => Ok(Box::new(ScriptedPolicy)),
    }
}

async fn run_agent_cmd(a: RunArgs) -> Result<()> {
    let policy = build_policy(&a.brain)?;
    let mode = if a.daemon {
        hakurei_agent::AgentMode::Daemon
    } else {
        hakurei_agent::AgentMode::Bounded { cap: a.turn_cap }
    };
    let mut client = hakurei_agent::BattleClient::connect(&a.addr, &a.subject)
        .await
        .with_context(|| format!("connect {}", a.addr))?;
    let outcome = hakurei_agent::run_agent(&mut client, policy.as_ref(), &a.entities, mode, a.pace_ms).await?;
    println!(
        "agent done: commands={} accepted={} denied={} last_tick={} winner={:?}",
        outcome.commands, outcome.accepted, outcome.denied, outcome.last_tick, outcome.winner
    );
    let _ = std::io::stdout().flush();
    Ok(())
}

async fn run_gateway_cmd(a: GatewayArgs) -> Result<()> {
    let client = hakurei_agent::BattleClient::connect(&a.addr, &a.subject)
        .await
        .with_context(|| format!("connect {} as {}", a.addr, a.subject))?;
    // Bridge stdin/stdout to the shared client. The external process drives
    // the battle through line-delimited JSON (see gateway::run_gateway).
    hakurei_agent::gateway::run_gateway(client, tokio::io::stdin(), tokio::io::stdout())
        .await
        .context("gateway loop")?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command_::Run(a) => run_agent_cmd(a).await,
        Command_::Gateway(a) => run_gateway_cmd(a).await,
    }
}
