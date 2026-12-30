//! Signing in from an app on the player's computer, and staying signed in.
//! Shared by the game and its launcher.

mod auth;
pub mod session_store;

pub use auth::*;
