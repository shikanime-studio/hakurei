//! hakurei-server: Tonic gRPC surface over the authoritative world sim.
//!
//! Module layout (issue #18 refactor — pure structure, no behavior change):
//! - `world` — the generated protobuf types (`include_proto!("world")`).
//! - `world_impl` — `WorldServiceImpl` + converters + the `WorldService` trait
//!   impl (the four RPCs: `Keepalive`/`Apply`/`Watch`/`Reset`).
//! - `ai` — the server-side AI driver + `ai_controlled` gate.
//! - `bootstrap` — `serve()` wiring the service into the OIDC interceptor.
//! - `auth` — OIDC bearer-token validation (issue #9).
//! - `obs` — metrics/telemetry.
//! - `persistence` — Postgres checkpoint backend (ADR-004).

pub mod ai;
pub mod accounts;
pub mod economy;
pub mod auth;
pub mod battle_registry;
pub mod bootstrap;
pub mod lobby;
pub mod obs;
pub mod overworld;
pub mod persistence;
pub mod sheet;
pub mod transport;
pub mod world_impl;

/// Generated protobuf types for the `world` package.
pub mod world {
    tonic::include_proto!("world");
}

pub use bootstrap::serve;
pub use bootstrap::serve_ephemeral;
pub use world_impl::WorldServiceImpl;
