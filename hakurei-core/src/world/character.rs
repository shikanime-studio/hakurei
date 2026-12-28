//! Character, spellcard, and faction data layer (#5).
//!
//! All data is hardcoded (2-3 characters per `characters.md §4`). Canon basis
//! lives in `lore.md`.

use std::borrow::Cow;

use crate::world::grid::AoeShape;
use crate::world::types::FactionId;

/// Identifier for a class (Reimu / Marisa / Cirno).
pub type ClassId = u32;

// Class IDs
pub const REIMU: ClassId = 0;
pub const MARISA: ClassId = 1;
pub const CIRNO: ClassId = 2;
/// Remilia Scarlet — SDM dungeon boss (lore.md §3 future candidate, realized).
pub const REMILIA: ClassId = 3;

// Faction IDs
pub const FACTION_HAKUREI: FactionId = 0;
pub const FACTION_FOREST: FactionId = 1;
pub const FACTION_MOUNTAIN: FactionId = 2;
/// Scarlet Devil Mansion (#128): TH06's antagonist house, distinct from
/// Youkai Mountain so chapter antagonists match canon geography.
pub const FACTION_SDM: FactionId = 3;
/// People on nobody's side, such as the fairies of Misty Lake. Those who fight
/// together in one battle still do not hurt each other on purpose.
pub const FACTION_UNALIGNED: FactionId = 4;

/// The two player-side factions fight as ONE alliance (#359): scenarios
/// spawn Hakurei and Forest units side by side and no mechanic targets
/// allies, so victory must be declared when every non-allied faction is
/// eliminated — not delayed until sudden death kills the surviving ally
/// faction too (the post-victory limbo that produced ~27% idle dead-air
/// at L1 and the #355 outcomeless draws). Authoritative statement of the
/// alliance; the leveled_balance gate's `is_player_team` (0 || 1) mirrors it.
pub const PLAYER_FACTIONS: [FactionId; 2] = [FACTION_HAKUREI, FACTION_FOREST];

/// True for the allied player-side factions (`PLAYER_FACTIONS`).
pub fn is_player_faction(f: FactionId) -> bool {
    PLAYER_FACTIONS.contains(&f)
}

/// Effect a spellcard inflicts on its targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SpellEffect {
    Damage(u32),
    Freeze,
    /// Deal `u32` damage; the caster heals for at least half of it (lifesteal).
    Drain(u32),
    /// #172: push every entity in the AoE `u32` cells directly away from the
    /// caster (stopped by bounds/occupancy). Pure positioning — no damage.
    Push(u32),
    /// #172: pull every entity in the AoE `u32` cells toward the caster
    /// (stopped by bounds/occupancy/the caster's own cell). No damage.
    Pull(u32),
    /// #172 slice 2: place a glyph on the AoE cells dealing `damage` per
    /// turn-start to enemies standing in it, lasting `duration` turns.
    Glyph {
        damage: u32,
        duration: u32,
    },
}

/// An equippable ability — the Dofus "spell" reskin (`data-model.md` §6).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Spellcard {
    /// Borrowed from the class table, or owned when loaded from a saved battle.
    pub name: Cow<'static, str>,
    pub ap_cost: u32,
    pub range: u32,
    pub aoe: AoeShape,
    pub effect: SpellEffect,
    /// Own turns before this card can be cast again. 0 is unlimited casts, 1
    /// is once per turn.
    #[serde(default)]
    pub cooldown: u32,
    /// Whether casting only announces the card. It then goes off at the start
    /// of the caster's next turn (see [`crate::world::DeclaredCard`]).
    #[serde(default)]
    pub declared: bool,
}

/// A faction — youkai faction ↔ Dofus nation (`data-model.md` §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Faction {
    pub id: FactionId,
    pub name: &'static str,
    pub relations: &'static [(FactionId, Relation)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Ally,
    Rival,
}

/// Returns the hardcoded faction list.
pub fn factions() -> &'static [Faction] {
    &[
        Faction {
            id: FACTION_HAKUREI,
            name: "Hakurei",
            relations: &[(FACTION_FOREST, Relation::Ally)],
        },
        Faction {
            id: FACTION_FOREST,
            name: "Forest of Magic",
            relations: &[
                (FACTION_HAKUREI, Relation::Ally),
                (FACTION_MOUNTAIN, Relation::Rival),
                (FACTION_SDM, Relation::Rival),
            ],
        },
        Faction {
            id: FACTION_MOUNTAIN,
            name: "Youkai Mountain",
            relations: &[(FACTION_FOREST, Relation::Rival)],
        },
        Faction {
            id: FACTION_SDM,
            name: "Scarlet Devil Mansion",
            // Isolationist house: rival to everyone, allied to no one.
            relations: &[
                (FACTION_HAKUREI, Relation::Rival),
                (FACTION_FOREST, Relation::Rival),
                (FACTION_MOUNTAIN, Relation::Rival),
            ],
        },
        Faction {
            id: FACTION_UNALIGNED,
            name: "Unaligned",
            relations: &[],
        },
    ]
}

/// Whether two factions are hostile toward each other for targeting/aggro.
///
/// Built from the relation graph in [`factions`]: allies are never hostile;
/// any faction with no declared relation to another (and any non-ally pair)
/// is hostile. Used as the single authority for "who is my enemy" by both the
/// server AI (`ai::decide`) and any client policy, so the board matches its
/// described teams (issue #64: skirmish is "Hakurei + Forest vs Mountain",
/// which requires Hakurei↔Forest to be non-hostile).
pub fn is_hostile(a: FactionId, b: FactionId) -> bool {
    if a == b {
        return false;
    }
    let allied = |x: FactionId, y: FactionId| -> bool {
        factions()
            .iter()
            .find(|f| f.id == x)
            .map(|f| {
                f.relations
                    .iter()
                    .any(|(id, r)| *r == Relation::Ally && *id == y)
            })
            .unwrap_or(false)
    };
    // Hostile unless either side declares the other an ally (relations are
    // treated as symmetric for targeting purposes).
    !(allied(a, b) || allied(b, a))
}

/// Reimu Hakurei's spellcard set (`characters.md` §2).
pub fn reimu_spellcards() -> Vec<Spellcard> {
    vec![
        Spellcard {
            name: "Dream Seal".into(),
            ap_cost: 3,
            range: 4,
            aoe: AoeShape::Single,
            effect: SpellEffect::Damage(10),
            cooldown: 0,
            declared: false,
        },
        Spellcard {
            name: "Hakurei/Yin Orb".into(),
            ap_cost: 4,
            range: 2,
            aoe: AoeShape::Radius(1),
            effect: SpellEffect::Damage(8),
            cooldown: 1,
            declared: false,
        },
        Spellcard {
            name: "Evil-Expelling".into(),
            ap_cost: 3,
            range: 1,
            aoe: AoeShape::Cross,
            effect: SpellEffect::Damage(12),
            cooldown: 1,
            declared: false,
        },
        // #172: displacement card — pushes targets 2 cells away from Reimu.
        // Pure positioning utility; gives the full kit a spatial control answer.
        Spellcard {
            name: "Fantasy Seal — Push".into(),
            ap_cost: 3,
            range: 3,
            aoe: AoeShape::Single,
            effect: SpellEffect::Push(2),
            cooldown: 2,
            declared: false,
        },
    ]
}

/// Marisa Kirisame's spellcard set.
pub fn marisa_spellcards() -> Vec<Spellcard> {
    vec![
        Spellcard {
            name: "Master Spark".into(),
            ap_cost: 5,
            range: 6,
            aoe: AoeShape::Beam(8),
            effect: SpellEffect::Damage(15),
            cooldown: 1,
            declared: false,
        },
        Spellcard {
            name: "Love Sign".into(),
            ap_cost: 3,
            range: 3,
            aoe: AoeShape::Single,
            effect: SpellEffect::Damage(9),
            cooldown: 0,
            declared: false,
        },
        Spellcard {
            name: "Stars".into(),
            ap_cost: 3,
            range: 4,
            aoe: AoeShape::Radius(1),
            effect: SpellEffect::Damage(7),
            cooldown: 1,
            declared: false,
        },
        // The slow, huge spark: it only lands on a target that cannot leave
        // the beam, so it asks for a freeze, a shove or a wall first.
        Spellcard {
            name: "Final Spark".into(),
            ap_cost: 5,
            range: 6,
            aoe: AoeShape::Beam(12),
            effect: SpellEffect::Damage(30),
            cooldown: 3,
            declared: true,
        },
    ]
}

/// Cirno's spellcard set.
pub fn cirno_spellcards() -> Vec<Spellcard> {
    vec![
        Spellcard {
            // #195: was 5 AP — 62.5% of Cirno's budget for a 1-turn skip made
            // the flagship CC card dead (critic panel consensus). At 3 AP,
            // freeze + Icicle Fall fits one turn: denial becomes setup for
            // damage, not a whole-turn tax.
            name: "Perfect Freeze".into(),
            ap_cost: 3,
            range: 3,
            aoe: AoeShape::Radius(1),
            effect: SpellEffect::Freeze,
            cooldown: 2,
            declared: false,
        },
        Spellcard {
            name: "Icicle Fall".into(),
            ap_cost: 3,
            range: 5,
            aoe: AoeShape::Single,
            effect: SpellEffect::Damage(8),
            cooldown: 0,
            declared: false,
        },
        Spellcard {
            name: "Cold Sign".into(),
            ap_cost: 2,
            range: 2,
            aoe: AoeShape::Cross,
            effect: SpellEffect::Damage(6),
            cooldown: 0,
            declared: false,
        },
    ]
}

/// Remilia Scarlet's spellcard set — fate manipulation + lifesteal brawler
/// (lore.md §3). Boss-grade AP budget.
pub fn remilia_spellcards() -> Vec<Spellcard> {
    vec![
        Spellcard {
            name: "Fate Steal".into(),
            ap_cost: 3,
            range: 6,
            aoe: AoeShape::Single,
            effect: SpellEffect::Drain(4),
            cooldown: 0,
            declared: false,
        },
        Spellcard {
            name: "Scarlet Needle".into(),
            ap_cost: 3,
            range: 1,
            aoe: AoeShape::Single,
            effect: SpellEffect::Damage(13),
            cooldown: 0,
            declared: false,
        },
        Spellcard {
            name: "Vampire Bite".into(),
            ap_cost: 5,
            range: 1,
            aoe: AoeShape::Radius(1),
            effect: SpellEffect::Drain(6),
            cooldown: 1,
            declared: false,
        },
        // #172 slice 2: zone denial — the vampire claims ground. Cheap, weak
        // per tick, but it compounds every turn the enemy loiters.
        Spellcard {
            name: "Scarlet Mist".into(),
            ap_cost: 2,
            range: 5,
            aoe: AoeShape::Radius(1),
            effect: SpellEffect::Glyph {
                damage: 3,
                duration: 3,
            },
            cooldown: 2,
            declared: false,
        },
    ]
}

/// Returns the spellcard set for a given class.
pub fn spellcards_for_class(class: ClassId) -> Vec<Spellcard> {
    match class {
        REIMU => reimu_spellcards(),
        MARISA => marisa_spellcards(),
        CIRNO => cirno_spellcards(),
        REMILIA => remilia_spellcards(),
        _ => vec![],
    }
}

/// Returns the (ap_budget, mp_budget) for a given class.
pub fn budget_for_class(class: ClassId) -> (u32, u32) {
    match class {
        // Budgets tightened (critic-panel it1: AP was non-binding — every
        // turn played itself at 10-11 vs 2-5 AP spells). New rule of thumb:
        // a full kit's total AP cost slightly exceeds one turn's budget, so
        // casting the best card + moving is a real trade-off.
        REIMU => (7, 5),
        MARISA => (8, 4),
        CIRNO => (7, 6),
        REMILIA => (8, 4),
        _ => (0, 0),
    }
}

/// Flavor for the deck/battle UI, keyed by card name so the struct literals
/// stay untouched: `(plain-language effect, original flavor line)`.
/// Flavor lines are original writing in Touhou's spirit — not verbatim
/// ZUN quotes (those stay copyrighted).
pub fn spellcard_flavor(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "Dream Seal" => (
            "Deal 10 damage to a single cell within range 4.",
            "The Hakurei seal answers to faith alone.",
        ),
        "Hakurei/Yin Orb" => (
            "Deal 8 damage in a 3x3 area around the target (range 2).",
            "Yin and yang, compressed into one orb.",
        ),
        "Evil-Expelling" => (
            "Deal 12 damage to the target and its 4 adjacent cells (range 1).",
            "Evil, be expelled — the shrine does not negotiate.",
        ),
        "Fantasy Seal — Push" => (
            "Push the target 2 cells directly away from you (range 3).",
            "Sealed space shoves back.",
        ),
        "Master Spark" => (
            "Deal 15 damage to everything in an 8-cell beam (range 6).",
            "The witch's signature — a star that does not miss.",
        ),
        "Final Spark" => (
            "Charge a 12-cell beam that deals 30 damage when your next turn starts.",
            "If the first one missed, build a bigger one.",
        ),
        "Love Sign" => (
            "Deal 9 damage to a single cell within range 3.",
            "Beware the sign of love — it burns.",
        ),
        "Stars" => (
            "Deal 7 damage in a 3x3 area around the target (range 4).",
            "Borrowed starlight, returned as shrapnel.",
        ),
        "Perfect Freeze" => (
            "Freeze the target area (3x3, range 3): enemies there skip a turn.",
            "The fairy of ice never misses a birthday.",
        ),
        "Icicle Fall" => (
            "Deal 8 damage to a single cell within range 5.",
            "The sky falls in needles.",
        ),
        "Cold Sign" => (
            "Deal 6 damage to the target and its 4 adjacent cells (range 2).",
            "A cold sign — the strongest one there is.",
        ),
        "Fate Steal" => (
            "Deal 4 damage and heal yourself for at least half of it (range 6).",
            "Your fate was never yours to keep.",
        ),
        "Scarlet Needle" => (
            "Deal 13 damage to a single adjacent cell (range 1).",
            "The devil's needle draws only red.",
        ),
        "Vampire Bite" => (
            "Deal 6 damage in a 3x3 area (range 1) and heal for at least half.",
            "A kiss with teeth.",
        ),
        "Scarlet Mist" => (
            "Linger 3 turns dealing 3 damage per turn in a 3x3 area (range 5).",
            "The mansion's fog remembers everyone.",
        ),
        _ => return None,
    })
}
