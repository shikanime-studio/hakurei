//! Combat world-sim module — the authoritative deterministic simulation core.
//!
//! This is the `step(state, command) -> (state, Vec<Event>)` seam from
//! issue #2. It is pure data + deterministic logic with no actor or transport
//! coupling (ADR-002 invariant).
//!
//! - `types` — `World`, `Entity`, `Command`, `Event`
//! - `grid` — isometric grid coords, Chebyshev/Manhattan range, AoE shapes
//! - `character` — spellcard, character, faction data layer (#5)
//! - `ai` — deterministic enemy AI policy
//! - `script` — what the scripts of content packs may order
//! - `sim` — the `step` function and turn engine (#2, #3)

pub mod ai;
pub mod character;
pub mod grid;
pub mod scenario;
pub mod script;
pub mod sim;
pub mod types;

pub use character::{
    CIRNO, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, FACTION_SDM, FACTION_UNALIGNED,
    MARISA, REIMU, REMILIA, Relation, SpellEffect, Spellcard, budget_for_class, cirno_spellcards,
    factions, marisa_spellcards, reimu_spellcards, spellcards_for_class,
};
pub use character::{ClassId, Faction};
pub use grid::{
    AoeShape, Coord, aoe_cells, chebyshev, in_bounds, manhattan, pathfind, reachable_cells,
};
pub use scenario::{Scenario, Spawn};
pub use sim::{step, step_end_turn};
pub use types::{
    Command, DeclaredCard, DrawCause, Entity, EntityId, Event, FactionId, KitSpec, SpellcardId,
    StatusKind, World,
};
