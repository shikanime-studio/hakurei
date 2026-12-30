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

/// An explicit loadout for spawning (#88): spellcard set + (ap, mp) budgets.
///
/// Data-only so scenarios, progression, or tests can construct kits without
/// touching the class table. The sim never mutates a KitSpec after spawn.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KitSpec {
    pub spellcards: Vec<crate::world::character::Spellcard>,
    pub budgets: (u32, u32),
}

/// #172 slice 2: a placed glyph — a stateful zone that damages entities
/// whose turn starts on it. Battle-transient; decays by remaining turns.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Glyph {
    /// Cells covered by this glyph (already bounds-checked at placement).
    pub cells: Vec<Coord>,
    /// Damage per turn-start spent standing on a glyph cell.
    pub damage: u32,
    /// Turns remaining (decrements each elapsed turn; glyph expires at 0).
    pub remaining: u32,
    /// Placing faction — the glyph only damages factions hostile to it.
    pub owner: FactionId,
}

/// A spellcard that its caster announced and that has not gone off yet.
///
/// Its cells are fixed when it is declared, so everyone else has one turn to
/// leave them. It resolves when the caster's next turn starts, unless it is
/// broken first (see [`World::declared`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeclaredCard {
    pub caster: EntityId,
    pub card: crate::world::character::Spellcard,
    pub cells: Vec<Coord>,
    /// Damage the caster can still take before the card breaks. `None` for a
    /// [`Counter`], which neither damage nor a new boss phase breaks.
    pub guard: Option<u32>,
}

/// A card a unit declares by itself, for free, as soon as it has lost `hp` HP
/// to enemy cards since its last turn. It is aimed at whoever dealt the last of
/// that damage, and replaces a card the unit had already declared.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Counter {
    pub card: crate::world::character::Spellcard,
    pub hp: u32,
}

/// Authoritative state of one battle.
///
/// `tick` is a monotonic revision that advances on every successful `step`.
/// `entities` maps each combatant/prop to its state. `turn_order` defines the
/// sequence in which entities act; `active_entity` is whose turn it is.
/// `winner` is set once a battle is decided; further commands are rejected.
/// Serializes completely: a battle loaded from storage continues exactly as
/// the original would have.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct World {
    pub tick: u64,
    pub entities: BTreeMap<EntityId, Entity>,
    pub turn_order: Vec<EntityId>,
    pub active_entity: EntityId,
    pub width: i32,
    pub height: i32,
    pub winner: Option<FactionId>,
    /// #172 slice 2: active glyphs (zone denial). Decays by turn; damages
    /// turn-starting entities on enemy glyph cells.
    pub glyphs: Vec<Glyph>,
    /// Declared spellcards waiting to go off, at most one per caster. One
    /// breaks when its caster takes `guard` damage, is frozen, enters a new
    /// boss phase or dies. A [`Counter`] only breaks on a freeze or death.
    #[serde(default)]
    pub declared: Vec<DeclaredCard>,
    /// Consecutive turns with no damage dealt. Drives the sudden-death
    /// escalation (issue #65) so a match can never tread water to the turn
    /// cap: once it passes `ESCALATION_THRESHOLD`, every entity takes chip
    /// damage each turn until a winner emerges.
    pub escalation: u32,
    /// Boss phase definitions per entity (#94). Entities without an entry
    /// never transition. Data-driven: at each `hp_threshold` (checked after
    /// any HP mutation) the entity's kit swaps to the paired spellcard set
    /// and a `PhaseChanged` event fires — the "named, sequenced, bounded"
    /// danmaku phases of canon boss duels (lore §5).
    pub boss_phases: BTreeMap<EntityId, BossPhases>,
    /// #227 AI-posture state: per-entity (tile, consecutive-casts-there).
    /// The turn engine also reads it to stop a boss that never moves.
    pub cast_streaks: BTreeMap<EntityId, (Coord, u32)>,
    /// #262: set when the sudden-death escalation chip kills the last living
    /// members of every faction in one pass (mutual annihilation). Terminal
    /// draw — `winner` stays `None` but the battle is OVER, distinct from an
    /// ongoing fight.
    pub mutual_elimination: bool,
}

/// Escalating spellcard phases for a boss-grade entity (#80/#94).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BossPhases {
    /// Descending HP thresholds. When current HP first drops to/below a
    /// threshold whose index is the next untriggered phase, the kit swaps.
    pub hp_thresholds: Vec<u32>,
    /// The spellcard set that replaces the base kit when this threshold
    /// triggers (same length semantics as `Entity::spellcard_set`).
    pub cards: Vec<Vec<crate::world::character::Spellcard>>,
    /// Transitions already fired in this battle (world-owned progress;
    /// never decreases, so healing back above a threshold cannot re-arm an
    /// earlier phase).
    pub fired: u32,
}

/// Per-entity combat state. Movement and action points are per-turn budgets
/// that reset at the start of each turn (#3). `alive` is false once HP reaches
/// zero; dead entities are skipped by the turn engine. `statuses` holds
/// active status effects (e.g. Frozen) until they expire at turn start.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub class: crate::world::character::ClassId,
    pub faction: FactionId,
    pub pos: Coord,
    pub hp: u32,
    pub max_hp: u32,
    pub ap: u32,
    pub mp: u32,
    pub alive: bool,
    pub statuses: Vec<StatusKind>,
    /// Set for one turn after a freeze thaws, so a victim always gets to act
    /// before it can be frozen again — this is what breaks the alternating
    /// chain-lock (issue #63).
    pub freeze_immune: bool,
    pub spellcard_set: Vec<crate::world::character::Spellcard>,
    /// Own turns left before a card can be cast again, by index into
    /// `spellcard_set`. A card that is not listed is ready.
    #[serde(default)]
    pub cooldowns: BTreeMap<u32, u32>,
    /// Near misses collected since this entity's last turn. Each one becomes
    /// an extra AP when its next turn starts.
    #[serde(default)]
    pub graze: u32,
    /// This entity's own (ap, mp) refresh budget (#91). Turn start restores
    /// from HERE, not the class table — so injected/leveled kits keep their
    /// budgets across turns. `None` = legacy behavior (derive from class),
    /// kept for snapshot-compat with pre-#91 checkpoints.
    pub budget: Option<(u32, u32)>,
    /// What this entity does when it is hurt too much in one round.
    #[serde(default)]
    pub counter: Option<Counter>,
    /// What decides more about this entity's turns than its cards do.
    #[serde(default)]
    pub script: Option<crate::world::script::Script>,
    /// HP lost to enemy cards since this entity's last turn started.
    #[serde(default)]
    pub round_damage: u32,
    /// #282 postmortem: damage this entity dealt over the battle. Decision
    /// support for the defeat postmortem — part of snapshots so the HUD can
    /// read it at battle end.
    pub damage_dealt: u32,
    /// #282: damage this entity took over the battle.
    pub damage_taken: u32,
    /// #282: turns this entity ended with unspent AP (wasted action economy
    /// — the postmortem's "you left AP on the table" line).
    pub idle_ap_turns: u32,
    /// #304: idle turns split by cause — starved (AP below the cheapest
    /// card's cost, nothing castable) vs banked (a card was affordable
    /// but the turn ended anyway). Sum always equals `idle_ap_turns`.
    pub idle_ap_starved_turns: u32,
    pub idle_ap_banked_turns: u32,
}

impl Entity {
    /// Whether this entity can still act (not dead).
    pub fn is_alive(&self) -> bool {
        self.alive
    }

    /// HP this entity can still lose this round before it declares its counter,
    /// or `None` if it has none left to declare.
    pub fn counter_in(&self) -> Option<u32> {
        let counter = self.counter.as_ref()?;
        counter
            .hp
            .checked_sub(self.round_damage)
            .filter(|hp| *hp > 0)
    }

    /// Whether the entity is currently frozen (cannot act this turn).
    pub fn is_frozen(&self) -> bool {
        self.statuses.contains(&StatusKind::Frozen)
    }
}

/// A command the server validates and applies to the world (#3, #4).
///
/// Illegal commands (insufficient AP/MP, out-of-range target, wrong actor's
/// turn, occupied cell, dead/frozen actor, battle already decided) produce
/// `Event::Rejected` and leave state unchanged.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// Why a battle ended in a draw (#267).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DrawCause {
    /// The sudden-death escalation chip killed the last members of every
    /// faction in the same pass (#262's terminal mutual elimination).
    MutualElimination,
}

/// A state delta produced by `step`. Mirrors the proto `Event` enum.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Event {
    /// A legal command was applied successfully.
    Stepped,
    /// An illegal command was rejected; state is unchanged.
    Rejected,
    /// A combatant took damage.
    Damage { target: EntityId, amount: u32 },
    /// A combatant was healed (lifesteal, future support cards).
    Healed { target: EntityId, amount: u32 },
    /// A combatant moved to a new cell (costing `mp_cost` MP).
    Moved {
        actor: EntityId,
        from: Coord,
        to: Coord,
        mp_cost: u32,
    },
    /// AP was spent on a spellcard (`ap_cost` points).
    SpellCast {
        caster: EntityId,
        card: SpellcardId,
        target: Coord,
        ap_cost: u32,
    },
    /// A combatant was frozen (Cirno Perfect Freeze status).
    StatusApplied {
        target: EntityId,
        status: StatusKind,
    },
    /// A status effect expired on the target.
    StatusEnded {
        target: EntityId,
        status: StatusKind,
    },
    /// A combatant was defeated (HP reached zero).
    Died { entity: EntityId },
    /// The turn advanced to the next entity.
    TurnEnded { next_entity: EntityId },
    /// A new entity's turn began, carrying its fresh AP/MP budget.
    TurnStarted { entity: EntityId, ap: u32, mp: u32 },
    /// One faction eliminated all others; the battle is decided.
    BattleEnded { winner: FactionId },
    /// #267: the battle ended with no surviving faction — a draw. Emitted
    /// instead of (alongside) the silent `World::mutual_elimination` flag so
    /// clients, observers, and the HUD can announce WHY the battle ended
    /// (accessibility: "mutual elimination — escalation chip wiped both
    /// teams") rather than seeing a vanished winner.
    Draw { cause: DrawCause },
    /// Sudden-death tick (issue #65): consecutive no-damage turns exceeded the
    /// threshold and every living entity took chip damage this turn.
    Escalation { damage: u32 },
    /// A boss entered its next spellcard phase (#94): `entity`'s kit was
    /// replaced by the phase set for `phase` (0-based index into
    /// `BossPhases::cards`) after HP crossed `hp_threshold`.
    PhaseChanged {
        entity: EntityId,
        phase: u32,
        hp_threshold: u32,
    },
    /// `caster` announced a spellcard that goes off when its next turn starts.
    CardDeclared { caster: EntityId, card: SpellcardId },
    /// `caster` was hurt enough to declare its [`Counter`].
    CounterDeclared { caster: EntityId },
    /// A declared spellcard went off.
    CardUnleashed { caster: EntityId },
    /// A declared spellcard was broken before it went off.
    CardBroken { caster: EntityId },
    /// An attack passed right next to `entity`, which earned graze.
    Grazed { entity: EntityId },
}

/// Status effects that can be applied to entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StatusKind {
    Frozen,
}
