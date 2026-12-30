use clap::{Parser, Subcommand};
use hakurei_gameserver_operator::{GameCluster, controller};
use kube::{Client, CustomResourceExt as _};

#[derive(Parser)]
#[command(about = "Kubernetes operator for clusters of game servers")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Look after the clusters.
    Run,
    /// Print the resource definition for Kubernetes.
    Crd,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match Args::parse().command {
        Command::Crd => {
            print!("{}", serde_saphyr::to_string(&GameCluster::crd())?);
            Ok(())
        }
        Command::Run => {
            let _otel = hakurei_gameserver::telemetry::init("hakurei-gameserver-operator", "info");
            controller::run(Client::try_default().await?).await
        }
    }
}
