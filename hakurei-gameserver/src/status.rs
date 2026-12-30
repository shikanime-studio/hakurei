//! What a server tells the operator of its cluster: how busy it is, and which
//! other servers it sees.
//!
//! It has a port of its own, because it needs no sign-in and players have no
//! business with it. Keep that port inside the cluster.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

use crate::cluster::Cluster;

/// Names the address to answer on, such as `0.0.0.0:50052`. Unset, a server
/// tells nobody.
pub const STATUS_ADDR: &str = "GAMESERVER_STATUS_ADDR";
/// Names where the other servers reach this one, for `Cluster::new`.
pub const NODE_URL: &str = "GAMESERVER_NODE_URL";
/// Where the answer is.
pub const STATUS_PATH: &str = "/status";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// Rooms in memory. A room that nobody uses leaves it after half an hour.
    pub rooms: u64,
    /// The URLs of the servers that share the rooms, this one included. Empty
    /// for a server that shares them with nobody.
    pub servers: Vec<String>,
    /// Whether this server can share its rooms at all, which takes a database
    /// and a URL.
    pub clustered: bool,
}

/// Answer the operator if `STATUS_ADDR` asks for it. Ends with an error only.
pub(crate) async fn serve(cluster: &Cluster) -> Result<(), String> {
    let Some(addr) = std::env::var(STATUS_ADDR).ok().filter(|a| !a.is_empty()) else {
        return std::future::pending().await;
    };
    let failed = |e| format!("{STATUS_ADDR}={addr}: {e}");
    let listener = TcpListener::bind(&addr).await.map_err(failed)?;
    let app = routes(cluster.clone());
    axum::serve(listener, app).await.map_err(failed)
}

fn routes(cluster: Cluster) -> Router {
    let status = |State(cluster): State<Cluster>| async move { Json(cluster.status()) };
    Router::new()
        .route(STATUS_PATH, get(status))
        .with_state(cluster)
}
