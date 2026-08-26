//! hakurei-core: domain + actors for the authoritative world simulation.
//!
//! The combat `World` (#2) is authoritative state, driven by the pure,
//! deterministic `step(state, command)` seam from issues #2–#5 (ADR-002).
//! Online/identity tracking (`presence`) was cut from the workspace (issue
//! #16): it was compiled and tested but never wired into production code, and
//! its responsibilities are now owned by the session/ownership layer (issues
//! #15/#20) instead of a separate Phoenix-style tree.

pub mod progression;
pub mod world;
