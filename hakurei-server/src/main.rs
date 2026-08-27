use clap::Parser;
use hakurei_server::serve;

#[derive(Parser)]
#[command(about = "Hakurei world-sim server")]
struct Args {
    /// Address to bind the gRPC server.
    #[arg(long, default_value = "0.0.0.0:50051")]
    addr: String,
    /// Path to TLS certificate file (PEM format).
    #[arg(long)]
    tls_cert: Option<String>,
    /// Path to TLS private key file (PEM format).
    #[arg(long)]
    tls_key: Option<String>,
}

// #211: check whether a socket addr is loopback.
fn is_loopback(addr: &std::net::SocketAddr) -> bool {
    addr.ip().is_loopback()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let _otel = hakurei_server::obs::init("hakurei-server");

    // #211: warn when binding a non-loopback address without auth.
    let addr: std::net::SocketAddr = args.addr.parse()?;
    if !is_loopback(&addr) && std::env::var("SSO_ISSUER_URL").is_err() {
        eprintln!(
            "WARNING: binding {} without SSO_ISSUER_URL — dev mode has no auth.\n
             Bind a loopback address, or set SSO_ISSUER_URL for production.",
            args.addr,
        );
    }

    let pair = serve().await?;

    // #211: TLS flags accepted but not yet functional; a future tonic
    // feature release will activate ServerCredentials::with_certificate.
    if args.tls_cert.is_some() || args.tls_key.is_some() {
        eprintln!("WARNING: --tls-cert / --tls-key supplied but TLS is not yet enabled in this build.\n         Set SSO_ISSUER_URL for production or use an upstream reverse proxy.");
    }

    tonic::transport::Server::builder()
        .add_service(pair.world)
        .add_service(pair.lobby)
        .add_service(pair.overworld)
        .serve(addr)
        .await?;
    Ok(())
}
