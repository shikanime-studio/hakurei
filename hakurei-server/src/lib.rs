//! hakurei-server: Hakurei on the game server SDK (`hakurei-gameserver`).
//!
//! The SDK runs and saves the battles, finds their owner among the servers and
//! carries events. This crate holds what is Hakurei's own:
//!
//! - `battle` — a battle: seats, turn limits, results
//! - `battles` — battles as rooms: commands, server turns, what they change
//! - `battle_service`, `lobby`, `overworld`, `story`, `social`,
//!   `trade_service`, `features` — the gRPC services
//! - `sheet`, `accounts`, `locations`, `groups`, `friends`, `guilds`, `bags`,
//!   `trades`, `economy` —
//!   what is saved, over `db`
//! - `bootstrap` — wires the services together
//! - `obs` — the game's metrics

pub mod accounts;
pub mod bags;
pub mod battle;
pub mod battle_service;
pub mod battles;
pub mod bootstrap;
pub mod contest_service;
pub mod contests;
pub mod db;
pub mod economy;
pub mod errand_service;
pub mod errands;
pub mod features;
pub mod friends;
pub mod groups;
pub mod guilds;
pub mod incident_service;
pub mod incidents;
pub mod lobby;
pub mod locations;
pub mod market;
pub mod news;
pub mod news_service;
pub mod obs;
pub mod overworld;
pub mod rank_service;
pub mod ranks;
pub mod safety;
pub mod sheet;
pub mod social;
pub mod story;
pub mod trade_service;
pub mod trades;

pub use bootstrap::{ServerState, serve, serve_ephemeral, services};
/// Parts of the SDK that every service uses.
pub use hakurei_gameserver::{auth, cluster, transport};
/// The generated wire types.
pub use hakurei_proto::world;
