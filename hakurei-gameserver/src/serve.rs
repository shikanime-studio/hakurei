//! Runs the gRPC services of a game, and stops them without losing a room.

use std::pin::pin;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::service::{Interceptor, Routes};
use tonic::transport::Server;
use tonic::{Request, Status};
use tonic_health::ServingStatus;
use tonic_health::server::HealthReporter;

use crate::auth::Auth;
use crate::calls::Observe;
use crate::cluster::Cluster;
use crate::duty::Duty;
use crate::status;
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

/// Longest wait for the answer to a request. Longer than a server waits for
/// another one, and than that one waits for the database. The answers of a stream
/// may take any time.
const ANSWER_FOR: Duration = Duration::from_secs(12);

/// The name under which the health service tells whether players should connect
/// to this server. Without a name, it tells whether the process works at all.
pub const READY: &str = "ready";

/// Keep telling whether this server can be used.
fn report(cluster: &Cluster, health: HealthReporter) -> Duty {
    let cluster = cluster.clone();
    Duty::new("report readiness", move || {
        let (cluster, health) = (cluster.clone(), health.clone());
        async move {
            loop {
                let status = match cluster.is_ready() {
                    true => ServingStatus::Serving,
                    false => ServingStatus::NotServing,
                };
                health.set_service_status(READY, status).await;
                cluster.next_beat().await;
            }
        }
    })
}

/// Serve `routes` on `listener` until `stop` resolves. Then hand the rooms to
/// the other servers, and finish what is still open.
///
/// The standard gRPC health service comes with it, for the probes of an
/// orchestrator. It needs no sign-in.
pub async fn serve(
    cluster: &Cluster,
    routes: Routes,
    server: Server,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
) -> Result<(), String> {
    let (reporter, health) = tonic_health::server::health_reporter();
    let _reporting = report(cluster, reporter);
    let routes = routes.add_service(health);
    let serving = server
        .layer(Observe::new(ANSWER_FOR))
        .timeout(ANSWER_FOR)
        // Ends the streams of clients that vanished.
        .http2_keepalive_interval(Some(Duration::from_secs(30)))
        .add_routes(routes)
        .serve_with_incoming_shutdown(TcpListenerStream::new(listener), cluster.stopped());
    let mut serving = pin!(serving);
    // The listener already accepts, so requests from other servers just wait.
    cluster.join().await?;
    // It goes on until the end, so that a server that stops is still counted.
    let mut telling = pin!(status::serve(cluster));
    tokio::select! {
        ended = &mut serving => return ended.map_err(|e| e.to_string()),
        Err(e) = &mut telling => return Err(e),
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
        Err(e) = telling => Err(e),
        () = leave => Ok(()),
    }
}
