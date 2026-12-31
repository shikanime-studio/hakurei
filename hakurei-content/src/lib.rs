//! hakurei-content: all game content (encounters, zones, campaigns, classes).
//!
//! Data crate — depends only on `hakurei-core`'s public schema (issue #77).
//! Adding content requires zero edits under `hakurei-core/src/`.
//!
//! Layering note: the four launch-class kits stay in
//! `hakurei-core::world::character` for historical parity; NEW classes (e.g.
//! Meiling, #107) ship entirely here and reach the battlefield through kit
//! injection (#88). Scenario/zone/campaign content also lives here.
//!
//! Content packs add to all of this without a new program: `pack` reads them and
//! `catalog` answers for everything (docs/content-packs.md).
//! XP rules live in `hakurei_core::progression`.

pub mod boss_attachments;
pub mod campaign;
mod catalog;
pub mod contest;
pub mod incident;
pub mod items;
pub mod land;
pub mod meiling;
pub mod netherworld;
mod pack;
pub mod residents;
pub mod scenarios;
pub mod sparring;
pub mod story;
pub mod templates;
pub mod tier_scaling;
pub mod zones;

pub use boss_attachments::{attach_boss_phases, remilia_sdm_phases};
pub use campaign::{Chapter, Progress, available_chapters, chapters, complete, find_chapter};
pub use catalog::{Catalog, catalog, load, load_without_packs, packs_folder};
pub use contest::{
    FAITH_PER_WIN, FAITH_PER_WIN_BEHIND, SIDES, Side, contested, contested_by, find_side,
};
pub use incident::{
    FEAST_OFFERINGS, FEAST_PLACE, FEAST_ZONE, INCIDENTS, Incident, duels_to_end, find_incident,
    incident_in,
};
pub use items::{
    DONATION_BOX, DONATION_ZONE, Help, ITEMS, Item, ItemKind, LOT_COUNT_MAX, LOT_PRICE_MAX,
    MARKET_DAYS, MARKET_ZONE, MATERIALS_PER_WIN, OFFERING, OFFERINGS_PER_WIN, crafts, find_item,
    market_fee, material_of,
};
pub use land::{Land, land};
pub use meiling::{MEILING, meiling_kit, meiling_spellcards, sdm_front_garden};
pub use netherworld::{YOUMU, YUYUKO};
pub use pack::{Character, Duel, Foe};
pub use residents::{KOMACHI, MOMIJI, NITORI, PARSEE, YUUGI};
pub use scenarios::{all_scenarios, find_scenario, scenario_story};
pub use sparring::{SPAR_GUEST, SPAR_HOST, SPARRING, sparring_ground};
pub use story::{Line, Objective, Step, current_step, find_step, steps};
pub use templates::{Boss, EncounterSpec, MapPreset, MobGroup, build_encounter, kit_overrides};
pub use tier_scaling::{apply_enemy_scaling, apply_enemy_tier_scaling};
pub use zones::{
    Place, PlaceKind, Road, SHRINE_CELL, Terrain, ZONE_SHRINE, Zone, ZoneRole, fight_place,
    find_place, find_zone, zones,
};

use hakurei_core::world::character::{ClassId, budget_for_class, spellcards_for_class};
use hakurei_core::world::script::Script;
use hakurei_core::world::types::{KitSpec, World};

/// The full kit of a class, whether core, this crate or a pack defines it.
pub fn kit_for_class(class: ClassId) -> KitSpec {
    match catalog().character(class) {
        Some(character) => character.kit.clone(),
        None => built_in_kit(class),
    }
}

/// The kit of a class that comes with the program, or an empty one.
pub(crate) fn built_in_kit(class: ClassId) -> KitSpec {
    match class {
        MEILING => meiling_kit(),
        YOUMU => netherworld::youmu_kit(),
        YUYUKO => netherworld::yuyuko_kit(),
        MOMIJI => residents::momiji_kit(),
        NITORI => residents::nitori_kit(),
        YUUGI => residents::yuugi_kit(),
        PARSEE => residents::parsee_kit(),
        KOMACHI => residents::komachi_kit(),
        _ => KitSpec {
            spellcards: spellcards_for_class(class),
            budgets: budget_for_class(class),
        },
    }
}

/// Give the classes that core does not know their cards. Core spawns them
/// with an empty hand.
pub fn equip_content_classes(world: &mut World) {
    let unarmed: Vec<_> = world
        .entities
        .values()
        .filter(|e| e.spellcard_set.is_empty())
        .map(|e| (e.id, e.class))
        .collect();
    for (id, class) in unarmed {
        world.equip(id, kit_for_class(class));
    }
}

/// Give the opponents of a duel the scripts that its pack has for them.
pub(crate) fn attach_scripts(world: &mut World, scenario: &str) {
    for (class, (name, cards)) in catalog().scripts_in(scenario) {
        for entity in world.entities.values_mut().filter(|e| e.class == class) {
            entity.script = Some(Script {
                name: name.clone(),
                cards: cards.clone(),
                memory: Vec::new(),
            });
        }
    }
}
