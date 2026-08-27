//! Headless shared game client for hakurei (issue #96 / #98).
//!
//! This crate is the single home for the gRPC `BattleService` client and the
//! read-only world projection every consumer needs. It deliberately contains
//! **no rendering, no winit, no GPU** — `hakurei-desktop` (Bevy) and
//! `hakurei-agent` (brains) both build on top of it instead of each vendoring
//! their own proto + regenerating a divergent client.
//!
//! Scope of this slice (slice 1/5 of #98):
//! - generated `BattleServiceClient` (one vendored `world.proto`)
//! - `WorldProjection` (snapshot → read-only state, mirrors the Bevy resource)
//! - `Command` queue types (Move / Cast / EndTurn)
//! - `connect` / `subscribe` / `apply` headless helpers
//!
//! Deferred to later slices: OIDC session/auth (currently `hakurei-app/src/
//! auth.rs`) and the session-state folding layer.

pub mod vision;
pub mod vision_stubs;
pub mod world {
    //! Generated gRPC types for the `world` package (ADR-0007).
    tonic::include_proto!("world");
}

use std::collections::HashMap;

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
/// each incoming snapshot (no local folding — ADR-0007). Mirrors the Bevy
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
}

impl WorldProjection {
    /// Fold a fresh `World` snapshot into the projection (wholesale replace).
    pub fn apply_snapshot(&mut self, world: &world::World) {
        self.tick = world.tick;
        self.active_entity = world.active_entity;
        self.width = world.width;
        self.height = world.height;
        self.winner = world.winner;
        self.entities = world.entities.iter().map(|e| (e.id, e.clone())).collect();
    }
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
