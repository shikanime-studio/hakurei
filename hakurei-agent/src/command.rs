//! Agent-local command + coordinate types.
//!
//! `hakurei-agent` does not depend on `hakurei_core`, so the commands it sends
//! to the server are expressed in its own vocabulary and translated to the
//! generated gRPC request types in `client.rs`. This keeps the agent a true
//! standalone client (issue #52).

/// Grid coordinate (owned by the agent; converted to `world::Coord` at the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
}

impl Coord {
    pub fn new(x: i32, y: i32) -> Self {
        Coord { x, y }
    }

    /// Chebyshev distance — the metric the battle grid uses for movement/range.
    pub fn cheb(&self, other: &Coord) -> i32 {
        ((self.x - other.x).abs()).max((self.y - other.y).abs())
    }
}

/// An entity id. Mirrors the server's `uint32` entity id on the wire.
pub type EntityId = u32;

/// A decision the agent wants to apply to the world this turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Move `actor` along an explicit path of grid coordinates.
    Move { actor: EntityId, path: Vec<Coord> },
    /// Cast spellcard `card_index` from `caster` at `target`.
    ApplySpellcard {
        caster: EntityId,
        card_index: u32,
        target: Coord,
    },
    /// End the current turn (advance to the next entity).
    EndTurn,
}
