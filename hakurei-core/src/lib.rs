//! hakurei-core: the deterministic battle simulation and progression rules.
//!
//! `world::step(state, command)` is the whole simulation (ADR-002). This crate
//! holds no actors, storage or transport: the server wraps each battle in an
//! actor and saves its state.

pub mod progression;
pub mod world;
