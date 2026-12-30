use std::net::SocketAddr;
use std::path::PathBuf;

use clap::Parser;
use hakurei_downloads::{Downloads, Release, SignIn, router};
use hakurei_gameserver::auth::JwtValidator;

/// Gives players the launcher, and the game to who signs in.
#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "127.0.0.1:8080")]
    addr: SocketAddr,
    /// The folder of the release.
    #[arg(long, env = "HAKUREI_RELEASE")]
    release: PathBuf,
    /// The game server that the launcher tells the game to use.
    #[arg(long, env = "HAKUREI_SERVER")]
    game_server: Option<String>,
    /// Who signs people in. The same as for the game server.
    #[arg(long, env = "SSO_ISSUER_URL", requires = "client_id")]
    issuer: Option<String>,
    #[arg(long, env = "SSO_CLIENT_ID")]
    client_id: Option<String>,
    /// What the launcher and the game ask for when someone signs in.
    #[arg(long, env = "SSO_SCOPES", default_value = "openid profile email")]
    scopes: String,
    /// Give the game to anyone who can reach this server.
    #[arg(long)]
    allow_insecure: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let sign_in = match (args.issuer, args.client_id) {
        (Some(issuer), Some(client_id)) => {
            let validator = JwtValidator::from_issuer(&issuer, &client_id).await?;
            let scope = args.scopes;
            Some((
                SignIn {
                    issuer,
                    client_id,
                    scope,
                },
                validator,
            ))
        }
        _ if args.addr.ip().is_loopback() || args.allow_insecure => None,
        _ => {
            return Err(format!(
                "refusing to bind non-loopback {} without SSO_ISSUER_URL; \
                 pass --allow-insecure to override (dev only)",
                args.addr
            )
            .into());
        }
    };
    let release = Release::read(&args.release)
        .map_err(|e| format!("no release in {}: {e}", args.release.display()))?;
    println!(
        "downloads: version {} with {} programs and {} files of content on {}",
        release.version,
        release.files.len(),
        release.content.len(),
        args.addr
    );

    let app = router(Downloads {
        release,
        game_server: args.game_server,
        sign_in,
    });
    let listener = tokio::net::TcpListener::bind(args.addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(stopped())
        .await?;
    Ok(())
}

/// Kubernetes says SIGTERM, a terminal Ctrl+C. Downloads that run may finish.
async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminated) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminated.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
