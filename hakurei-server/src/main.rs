use clap::Parser;
use hakurei_server::ServerState;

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
    /// #211: explicitly permit a non-loopback bind without SSO_ISSUER_URL.
    /// Without this flag, that combination FAILS startup.
    #[arg(long)]
    allow_insecure: bool,
}

// #211: check whether a socket addr is loopback.
fn is_loopback(addr: &std::net::SocketAddr) -> bool {
    addr.ip().is_loopback()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // jsonwebtoken 10 resolves its process-level CryptoProvider lazily; on
    // windows-gnu that resolution fails with no provider installed. Install
    // the pure-Rust one explicitly before the first JWT use (#344).
    let _ = jsonwebtoken::crypto::rust_crypto::DEFAULT_PROVIDER.install_default();

    let args = Args::parse();
    let _otel = hakurei_server::obs::init("hakurei-server");

    // #211: refuse (or warn with --allow-insecure) a non-loopback bind in
    // unauthenticated dev mode.
    let addr: std::net::SocketAddr = args.addr.parse()?;
    if !is_loopback(&addr) && std::env::var("SSO_ISSUER_URL").is_err() {
        if args.allow_insecure {
            eprintln!(
                "WARNING: binding {} without SSO_ISSUER_URL (--allow-insecure set) — dev mode has no auth.",
                args.addr
            );
        } else {
            return Err(format!(
                "refusing to bind non-loopback {addr} without SSO_ISSUER_URL; \
                 pass --allow-insecure to override (dev only)"
            )
            .into());
        }
    }

    // #211: TLS is functional — both flags are required together.
    let tls = match (&args.tls_cert, &args.tls_key) {
        (Some(cert), Some(key)) => Some(hakurei_server::transport::load_server_tls(cert, key)?),
        (None, None) => None,
        _ => return Err("--tls-cert and --tls-key must be supplied together (or neither)".into()),
    };
    if tls.is_none() && !is_loopback(&addr) {
        eprintln!(
            "WARNING: {} is plaintext (no --tls-cert/--tls-key); \
             prefer TLS or an upstream reverse proxy (docs/transport-tls.md).",
            args.addr
        );
    }

    let clustered = std::env::var_os("HAKUREI_NODE_URL").is_some();
    if clustered && tls.is_some() {
        return Err("HAKUREI_NODE_URL does not work with --tls-cert yet; \
                    end TLS in front of the servers instead"
            .into());
    }

    let server = match tls {
        Some(tls_config) => tonic::transport::Server::builder().tls_config(tls_config)?,
        None => tonic::transport::Server::builder(),
    };
    let state = ServerState::from_env().await?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    hakurei_server::serve(&state, server, listener, stop_signal()).await?;
    Ok(())
}

/// Resolves when the process is asked to stop: Ctrl-C, or SIGTERM from an
/// orchestrator.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
