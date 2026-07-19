//! Authoritative world-sim for Gensokyo (single universe, ADR-001).
//!
//! This crate is the one testable seam (spec #1): a deterministic
//! `step(state, command) -> (state, events)` with no I/O. Networking and
//! persistence (ADR-003/004) speak *these* types later.

/// The whole mutable world. Minimal now: nothing meaningful yet, but this is
/// the shape downstream slices (#3-#5) will grow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct World {
    /// Monotonic counter, bumped by side-effecting commands.
    pub tick: u64,
}

/// A request to mutate the world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// No-op that must still advance the seam deterministically.
    Noop,
}

/// Something the world did in response to a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The command was rejected; world state is unchanged.
    Rejected,
    /// The command was accepted (currently only Noop).
    Stepped,
}

/// Apply `command` to `state`, returning the next state and emitted events.
///
/// Determinism invariant (ADR-002 / #1): identical `(state, command)` inputs
/// always yield identical `(state, events)` outputs. Illegal commands return
/// the **unchanged** state plus `Event::Rejected`.
pub fn step(state: &World, command: &Command) -> (World, Vec<Event>) {
    match command {
        Command::Noop => {
            let mut next = state.clone();
            next.tick = next.tick.wrapping_add(1);
            (next, vec![Event::Stepped])
        }
    }
}
