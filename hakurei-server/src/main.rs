use clap::Parser;
use hakurei_server::serve;

#[derive(Parser)]
#[command(about = "Hakurei world-sim server")]
struct Args {
    /// Address to bind the gRPC server.
    #[arg(long, default_value = "0.0.0.0:50051")]
    addr: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let _otel = hakurei_server::obs::init("hakurei-server");
    let addr = args.addr.parse()?;
    let pair = serve().await?;
    tracing::info!(%addr, "hakurei-server listening");
    tonic::transport::Server::builder()
        .add_service(pair.world)
        .add_service(pair.lobby)
        .add_service(pair.overworld)
        .serve(addr)
        .await?;
    Ok(())
}
