//! hakurei-content: all game content (encounters, zones, campaigns, classes).
//!
//! Data crate — depends only on `hakurei-core`'s public schema (issue #77).
//! Adding content requires zero edits under `hakurei-core/src/`.
//!
//! Layering note: the four launch-class kits stay in
//! `hakurei-core::world::character` for historical parity; NEW classes (e.g.
//! Meiling, #107) ship entirely here and reach the battlefield through kit
//! injection (#88). Scenario/zone/campaign content also lives here.
//! XP rules live in `hakurei_core::progression`.

pub mod boss_attachments;
pub mod campaign;
pub mod land;
pub mod meiling;
pub mod scenarios;
pub mod templates;
pub mod tier_scaling;
pub mod zones;

pub use boss_attachments::{attach_boss_phases, remilia_sdm_phases};
pub use campaign::{CHAPTERS, Chapter, Progress, available_chapters, complete, find_chapter};
pub use land::{Land, land};
pub use meiling::{MEILING, meiling_kit, meiling_spellcards, sdm_front_garden};
pub use scenarios::{all_scenarios, find_scenario, scenario_story};
pub use templates::{Boss, EncounterSpec, MapPreset, MobGroup, build_encounter, kit_overrides};
pub use tier_scaling::{apply_enemy_scaling, apply_enemy_tier_scaling};
pub use zones::{
    Place, PlaceKind, Road, SHRINE_CELL, Terrain, ZONE_SHRINE, ZONES, Zone, ZoneRole, find_place,
    find_zone,
};
