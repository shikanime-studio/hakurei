#![doc = include_str!("../README.md")]

mod actor;
pub mod auth;
mod calls;
pub mod cluster;
mod duty;
pub mod flags;
pub mod follow;
pub mod pg;
pub mod post;
mod room;
mod rooms;
pub mod serve;
pub mod status;
pub mod store;
pub mod telemetry;
pub mod transport;

pub use room::{Command, Game, Room, RoomError, Step};
pub use rooms::{Rooms, View};
pub use store::StoreError;
