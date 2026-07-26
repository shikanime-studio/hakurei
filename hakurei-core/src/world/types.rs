//! Core wire types for the combat simulation (#2).
//!
//! `World`, `Command`, and `Event` are the only types on the `step` seam. They
//! are plain data with no actor coupling — the simulation is pure and
//! deterministic (ADR-002 invariant).

use std::collections::BTreeMap;

use crate::world::grid::Coord;

/// Monotonic identifier for an entity within the world.
pub type EntityId = u32;

/// Identifier for a spellcard (indexes into a character's spellcard set).
pub type SpellcardId = u32;

/// Identifier for a faction (youkai factions ↔ Dofus nations).
pub type FactionId = u32;

/// Authoritative Gensokyo world state — the single shared universe (ADR-001).
///
/// `tick` is a monotonic revision that advances on every successful `step`.
/// `entities` maps each combatant/prop to its state. `turn_order` defines the
/// sequence in which entities act; `active_entity` is whose turn it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub tick: u64,
    pub entities: BTreeMap<EntityId, Entity>,
    pub turn_order: Vec<EntityId>,
    pub active_entity: EntityId,
    pub width: i32,
    pub height: i32,
}

/// Per-entity combat state. Movement and action points are per-turn budgets
/// that reset at the start of each turn (#3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    pub id: EntityId,
    pub class: crate::world::character::ClassId,
    pub faction: FactionId,
    pub pos: Coord,
    pub hp: u32,
    pub max_hp: u32,
    pub ap: u32,
    pub mp: u32,
    pub spellcard_set: Vec<crate::world::character::Spellcard>,
}

/// A command the server validates and applies to the world (#3, #4).
///
/// Illegal commands (insufficient AP/MP, out-of-range target, wrong actor's
/// turn) produce `Event::Rejected` and leave state unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Cast a spellcard from `caster` targeting `target` cell.
    ApplySpellcard {
        caster: EntityId,
        card_index: u32,
        target: Coord,
    },
    /// Move `actor` along a path. MP cost = path length (each step = 1 MP).
    Move { actor: EntityId, path: Vec<Coord> },
    /// End the current entity's turn, advancing to the next in turn order.
    EndTurn,
}

/// A state delta produced by `step`. Mirrors the proto `Event` enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A legal command was applied successfully.
    Stepped,
    /// An illegal command was rejected; state is unchanged.
    Rejected,
    /// A combatant took damage.
    Damage { target: EntityId, amount: u32 },
    /// A combatant moved to a new cell.
    Moved {
        actor: EntityId,
        from: Coord,
        to: Coord,
    },
    /// AP was spent on a spellcard.
    SpellCast {
        caster: EntityId,
        card: SpellcardId,
        target: Coord,
    },
    /// A combatant was frozen (Cirno Perfect Freeze status).
    StatusApplied {
        target: EntityId,
        status: StatusKind,
    },
    /// The turn advanced to the next entity.
    TurnEnded { next_entity: EntityId },
}

/// Status effects that can be applied to entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Frozen,
}
