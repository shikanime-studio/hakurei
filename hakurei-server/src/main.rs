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
    let addr = args.addr.parse()?;
    tonic::transport::Server::builder()
        .add_service(serve().await)
        .serve(addr)
        .await?;
    Ok(())
}
