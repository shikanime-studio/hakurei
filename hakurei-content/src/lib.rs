//! hakurei-content: all game content (encounters, zones, campaigns).
//!
//! Data crate — depends only on `hakurei-core`'s public schema (issue #77).
//! Adding content requires zero edits under `hakurei-core/src/`.
//!
//! Layering note: class kits/budgets stay in `hakurei-core::world::character`
//! until #79 (progression) introduces per-entity kit injection — keeping them
//! single-sourced avoids drift. Scenario/zone/campaign content lives here.

pub mod campaign;
pub mod scenarios;
pub mod xp;

pub use campaign::{
    available_chapters, complete, find_chapter, Chapter, Progress, CHAPTERS,
};
pub use scenarios::{all_scenarios, find_scenario, find_zone, Zone, ZoneRole, ZONES};
pub use xp::{award_xp, BattleOutcome, XpInput, XP_DRAW, XP_LOSS, XP_PER_SURVIVOR, XP_WIN};
