//! hakurei-server: the authoritative game server.
//!
//! - `battle` — one actor per battle: rules, server turns, results
//! - `battles` — the battles this server has in memory
//! - `cluster` — which server owns which battle, and how to reach it
//! - `battle_store`, `sheet`, `accounts`, `economy` — what is saved, over `db`
//! - `battle_service`, `lobby`, `overworld`, `story` — the gRPC services
//! - `social`, `groups`, `friends`, `guilds`, `post` — names, chat, who belongs together, and
//!   how events reach players anywhere
//! - `bootstrap` — wires the services together
//! - `auth`, `transport`, `obs` — bearer tokens, TLS and limits, telemetry

pub mod accounts;
pub mod auth;
pub mod battle;
pub mod battle_service;
pub mod battle_store;
pub mod battles;
pub mod bootstrap;
pub mod cluster;
pub mod db;
pub mod economy;
pub mod friends;
pub mod groups;
pub mod guilds;
pub mod lobby;
pub mod locations;
pub mod obs;
pub mod overworld;
pub mod post;
pub mod sheet;
pub mod social;
pub mod story;
pub mod transport;

pub use bootstrap::{ServerState, serve, serve_ephemeral, services};
/// The generated wire types.
pub use hakurei_proto::world;
