//! Headless shared game client for hakurei (issue #96 / #98).
//!
//! This crate is the single home for the gRPC `BattleService` client and the
//! read-only world projection every consumer needs. It deliberately contains
//! **no rendering, no winit, no GPU** — `hakurei-app` (gpui) and
//! `hakurei-agent` (brains) both build on top of it instead of each vendoring
//! their own proto + regenerating a divergent client.
//!
//! Scope of this slice (slice 1/5 of #98):
//! - the generated `BattleServiceClient`, re-exported from `hakurei-proto`
//! - `WorldProjection` (snapshot → read-only state, a plain value)
//! - `Command` queue types (Move / Cast / EndTurn)
//! - `connect` / `subscribe` / `apply` headless helpers
//!
//! Deferred to later slices: OIDC session/auth (currently `hakurei-app/src/
//! auth.rs`) and the session-state folding layer.

pub use hakurei_proto::world;

use std::collections::HashMap;
use std::time::Duration;

/// A command the client wants the server to apply (ADR-0007: one RPC per verb
/// instead of a generic Apply envelope). Mirrors `hakurei-app/src/net.rs`.
#[derive(Debug, Clone)]
pub enum Command {
    Move {
        actor: u32,
        path: Vec<world::Coord>,
    },
    Cast {
        caster: u32,
        card_index: u32,
        target: world::Coord,
    },
    EndTurn,
}

/// The read-only world projection held by a consumer, replaced wholesale by
/// each incoming snapshot (no local folding — ADR-0007). Mirrors the client's
/// `WorldProjection` resource so desktop and agent share one shape.
#[derive(Debug, Clone, Default)]
pub struct WorldProjection {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub winner: Option<u32>,
    pub entities: HashMap<u32, world::EntityState>,
    /// Set when the last applied command was rejected by the server.
    pub flash_rejected: bool,
    /// Human-readable reason the last command was rejected (from the server's
    /// Event::Rejected payload, if available). #204: surface near the cursor or
    /// in the HUD so players understand why a cast was refused (adjacency-
    /// blocked, out-of-range, insufficient AP, frozen, etc.) instead of a
    /// silent flash.
    pub rejection_reason: Option<String>,
    /// #208: server build version reported on the latest snapshot. `None`
    /// until the first snapshot arrives.
    pub server_version: Option<String>,
    /// #208: set when the server version differs from this client's build —
    /// surfaced as a clear error instead of later opaque skew failures.
    pub version_mismatch: Option<String>,
}

impl WorldProjection {
    /// Fold a fresh `World` snapshot into the projection (wholesale replace).
    /// #208: captures the server version and flags skew on first contact.
    pub fn apply_snapshot(&mut self, world: &world::World) {
        self.tick = world.tick;
        self.active_entity = world.active_entity;
        self.width = world.width;
        self.height = world.height;
        self.winner = world.winner;
        self.entities = world.entities.iter().map(|e| (e.id, e.clone())).collect();
        let server = Some(world.server_version.clone());
        if self.server_version.is_none() {
            // First snapshot: record the server build and compare.
            let mine = env!("CARGO_PKG_VERSION").to_string();
            if server.as_deref() != Some(mine.as_str()) {
                self.version_mismatch = Some(format!(
                    "server v{} != client v{mine} — update one side",
                    server.as_deref().unwrap_or("?")
                ));
            }
        }
        self.server_version = server;
    }
}

/// The endpoint at `addr`. An `https://` address uses TLS and trusts the public
/// certificate authorities; `Endpoint::from_shared` alone would refuse it.
///
/// A server that vanished without a word is noticed within about 15 seconds,
/// also under an open stream.
pub fn endpoint(addr: &str) -> Result<tonic::transport::Endpoint, tonic::transport::Error> {
    let endpoint = tonic::transport::Endpoint::new(addr.to_string())?;
    Ok(endpoint
        .connect_timeout(Duration::from_secs(5))
        // For the start of an answer. A stream then takes as long as it likes.
        .timeout(Duration::from_secs(15))
        .http2_keep_alive_interval(Duration::from_secs(10))
        .keep_alive_timeout(Duration::from_secs(5)))
}

/// Connect to a hakurei-server at `addr` and return a `BattleServiceClient`.
pub async fn connect(
    addr: &str,
) -> Result<
    world::battle_service_client::BattleServiceClient<tonic::transport::Channel>,
    tonic::transport::Error,
> {
    world::battle_service_client::BattleServiceClient::connect(addr.to_string()).await
}

/// #211: explicit client-side message-size bounds (mirrors the server's).
pub const MESSAGE_SIZE_BOUNDS: (usize, usize) = (4 * 1024 * 1024, 4 * 1024 * 1024);

/// Connect with explicit message-size bounds applied to the channel.
pub fn apply_bounds(
    client: world::battle_service_client::BattleServiceClient<tonic::transport::Channel>,
) -> world::battle_service_client::BattleServiceClient<tonic::transport::Channel> {
    let (decode, encode) = MESSAGE_SIZE_BOUNDS;
    client
        .max_decoding_message_size(decode)
        .max_encoding_message_size(encode)
}

/// #211: connect over TLS. `domain` must match the server certificate's SAN.
/// When `ca_pem` is `Some`, the provided CA is trusted; otherwise the system
/// root store is used (`tls-native-roots`-style behavior via rustls).
pub async fn connect_tls(
    addr: &str,
    domain: &str,
    ca_pem: Option<&[u8]>,
) -> Result<
    world::battle_service_client::BattleServiceClient<tonic::transport::Channel>,
    Box<dyn std::error::Error + Send + Sync>,
> {
    use tonic::transport::{Certificate, ClientTlsConfig};
    let mut tls = ClientTlsConfig::new().domain_name(domain.to_string());
    if let Some(pem) = ca_pem {
        tls = tls.ca_certificate(Certificate::from_pem(pem));
    }
    let endpoint = tonic::transport::Endpoint::from_shared(addr.to_string())?.tls_config(tls)?;
    let channel: tonic::transport::Channel = endpoint.connect().await?;
    let (decode, encode) = MESSAGE_SIZE_BOUNDS;
    let client = world::battle_service_client::BattleServiceClient::new(channel)
        .max_decoding_message_size(decode)
        .max_encoding_message_size(encode);
    Ok(client)
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;

    /// First byte that a client sends to a server at `scheme://`.
    async fn first_byte(scheme: &str) -> u8 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("{scheme}://{}", listener.local_addr().unwrap());
        let endpoint = super::endpoint(&addr).unwrap();
        let client = tokio::spawn(async move { endpoint.connect().await });
        let (mut socket, _) = listener.accept().await.unwrap();
        let byte = socket.read_u8().await.unwrap();
        client.abort();
        byte
    }

    #[tokio::test]
    async fn https_addresses_use_tls() {
        const TLS_HANDSHAKE: u8 = 0x16;
        assert_eq!(first_byte("https").await, TLS_HANDSHAKE);
        assert_eq!(first_byte("http").await, b'P'); // HTTP/2 preface
    }
}
