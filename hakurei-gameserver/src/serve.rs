//! Runs the gRPC services of a game, and stops them without losing a room.

use std::pin::pin;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::service::{Interceptor, Routes};
use tonic::transport::Server;
use tonic::{Request, Status};

use crate::auth::Auth;
use crate::cluster::Cluster;
use crate::transport::TransportGuard;

/// Checks every request before it reaches a service: first the load, then who
/// sent it (ADR-0006). Wrap each service in a clone of the same gate.
#[derive(Clone)]
pub struct Gate {
    guard: TransportGuard,
    auth: Auth,
}

impl Gate {
    pub fn new(auth: Auth, guard: TransportGuard) -> Self {
        Self { guard, auth }
    }
}

impl Interceptor for Gate {
    fn call(&mut self, request: Request<()>) -> Result<Request<()>, Status> {
        let _slot = self.guard.acquire()?;
        self.auth.interceptor()(request)
    }
}

/// How long open requests may take to finish once the server stops.
const DRAIN_FOR: Duration = Duration::from_secs(10);

/// Serve `routes` on `listener` until `stop` resolves. Then hand the rooms to
/// the other servers, and finish what is still open.
pub async fn serve(
    cluster: &Cluster,
    routes: Routes,
    server: Server,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
) -> Result<(), String> {
    let serving = server
        // Ends the streams of clients that vanished.
        .http2_keepalive_interval(Some(Duration::from_secs(30)))
        .add_routes(routes)
        .serve_with_incoming_shutdown(TcpListenerStream::new(listener), cluster.stopped());
    let mut serving = pin!(serving);
    // The listener already accepts, so requests from other servers just wait.
    cluster.join().await?;
    tokio::select! {
        ended = &mut serving => return ended.map_err(|e| e.to_string()),
        () = stop => {}
    }
    tracing::info!("stopping");
    // Keep answering while the others take over.
    let leave = async {
        cluster.leave().await;
        tokio::time::sleep(DRAIN_FOR).await;
    };
    tokio::select! {
        ended = serving => ended.map_err(|e| e.to_string()),
        () = leave => Ok(()),
    }
}
