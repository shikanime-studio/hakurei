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
pub mod eientei;
pub mod items;
pub mod land;
pub mod meiling;
pub mod netherworld;
pub mod residents;
pub mod scenarios;
pub mod sparring;
pub mod story;
pub mod templates;
pub mod tier_scaling;
pub mod zones;

pub use boss_attachments::{attach_boss_phases, remilia_sdm_phases};
pub use campaign::{CHAPTERS, Chapter, Progress, available_chapters, complete, find_chapter};
pub use eientei::{EIRIN, KAGUYA, MOKOU, REISEN, TEWI};
pub use items::{
    DONATION_BOX, DONATION_ZONE, Help, ITEMS, Item, ItemKind, LOT_COUNT_MAX, LOT_PRICE_MAX,
    MARKET_DAYS, MARKET_ZONE, MATERIALS_PER_WIN, OFFERING, OFFERINGS_PER_WIN, crafts, find_item,
    market_fee, material_of,
};
pub use land::{Land, land};
pub use meiling::{MEILING, meiling_kit, meiling_spellcards, sdm_front_garden};
pub use netherworld::{YOUMU, YUYUKO};
pub use residents::{KOMACHI, MOMIJI, NITORI, PARSEE, YUUGI};
pub use scenarios::{all_scenarios, find_scenario, scenario_story};
pub use sparring::{SPAR_GUEST, SPAR_HOST, SPARRING, sparring_ground};
pub use story::{Line, Objective, STEPS, Step, current_step, find_step};
pub use templates::{Boss, EncounterSpec, MapPreset, MobGroup, build_encounter, kit_overrides};
pub use tier_scaling::{apply_enemy_scaling, apply_enemy_tier_scaling};
pub use zones::{
    Place, PlaceKind, Road, SHRINE_CELL, Terrain, ZONE_SHRINE, ZONES, Zone, ZoneRole, fight_place,
    find_place, find_zone,
};

use hakurei_core::world::character::{ClassId, budget_for_class, spellcards_for_class};
use hakurei_core::world::types::{KitSpec, World};

/// The full kit of a class, whether core or this crate defines it.
pub fn kit_for_class(class: ClassId) -> KitSpec {
    match class {
        MEILING => meiling_kit(),
        YOUMU => netherworld::youmu_kit(),
        YUYUKO => netherworld::yuyuko_kit(),
        MOKOU => eientei::mokou_kit(),
        REISEN => eientei::reisen_kit(),
        TEWI => eientei::tewi_kit(),
        KAGUYA => eientei::kaguya_kit(),
        EIRIN => eientei::eirin_kit(),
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

/// Give the classes that only this crate knows their cards. Core spawns them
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
