//! Thin client-side view of the world, fed to a [`DecidePolicy`](crate::policy::DecidePolicy).
//!
//! `WorldView` is the projection an agent receives each turn. It is derived
//! from the gRPC `World` snapshot (see `hakurei_client::world`) so no server internals
//! leak into policy code. `hakurei-agent` depends only on its own types here.

use crate::command::{Command, Coord, EntityId};
use hakurei_client::world::EntityState;
use serde::{Deserialize, Serialize};

/// A spellcard capability projected from the server (proto `SpellcardInfo`).
/// Lets the standalone policy pick a castable card without hakurei_core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellcardView {
    pub ap_cost: u32,
    pub range: u32,
    pub effect: u32, // 0=Damage, 1=Freeze, 2=Drain, 3=Push, 4=Pull, 5=Glyph
    /// #169 blast simulation: Damage/Drain amount (0 for Freeze).
    pub power: u32,
    /// #169 blast shape: 0=Single, 1=Cross (+4 orthogonal), 2=Radius, 3=Beam from the caster.
    pub aoe: u32,
    /// #169 blast radius when `aoe == 2`, beam length when `aoe == 3`.
    pub aoe_radius: u32,
    /// Whether the card can be cast this turn: it is not resting, and it is not
    /// a second declaration on top of a waiting one.
    pub ready: bool,
}

/// Per-entity view exposed to policies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityView {
    pub id: EntityId,
    pub faction: u32,
    pub x: i32,
    pub y: i32,
    pub hp: u32,
    pub max_hp: u32,
    pub ap: u32,
    pub mp: u32,
    pub alive: bool,
    /// #169 situational decisions: is this entity currently locked?
    pub frozen: bool,
    pub spellcards: Vec<SpellcardView>,
}

/// The world as seen by an agent on its turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldView {
    pub tick: u64,
    pub active_entity: EntityId,
    pub width: i32,
    pub height: i32,
    pub winner: Option<u32>,
    pub entities: Vec<EntityView>,
    /// Cells a declared card will hit, with its caster (who is spared).
    pub declared: Vec<(EntityId, Vec<Coord>)>,
}

impl WorldView {
    /// Build a `WorldView` from a gRPC `World` snapshot.
    pub fn from_proto(w: &hakurei_client::world::World) -> Self {
        WorldView {
            tick: w.tick,
            active_entity: w.active_entity,
            width: w.width as i32,
            height: w.height as i32,
            winner: w.winner,
            entities: w
                .entities
                .iter()
                .map(|e: &EntityState| EntityView {
                    id: e.id,
                    faction: e.faction,
                    x: e.pos.as_ref().map(|c| c.x).unwrap_or(0),
                    y: e.pos.as_ref().map(|c| c.y).unwrap_or(0),
                    hp: e.hp,
                    max_hp: e.max_hp,
                    ap: e.ap,
                    mp: e.mp,
                    alive: e.alive,
                    frozen: e.frozen,
                    spellcards: e
                        .spellcards
                        .iter()
                        .map(|c| SpellcardView {
                            ap_cost: c.ap_cost,
                            range: c.range,
                            effect: c.effect,
                            power: c.power,
                            aoe: c.aoe,
                            aoe_radius: c.aoe_radius,
                            ready: c.resting == 0
                                && !(c.declared && w.declared.iter().any(|d| d.caster == e.id)),
                        })
                        .collect(),
                })
                .collect(),
            declared: w
                .declared
                .iter()
                .map(|d| {
                    let cells = d.cells.iter().map(|c| Coord::new(c.x, c.y)).collect();
                    (d.caster, cells)
                })
                .collect(),
        }
    }
}

/// Faction IDs mirror `hakurei_core::world::character`.
pub const FACTION_HAKUREI: u32 = 0;
pub const FACTION_FOREST: u32 = 1;
pub const FACTION_MOUNTAIN: u32 = 2;

/// Whether two factions are enemies for targeting/aggro purposes.
///
/// Encodes the ally graph declared in `hakurei_core::world::character::factions`:
/// Hakurei and Forest of Magic are allied (the "2v2" skirmish/misty_lake teams);
/// everyone else is hostile. A unit never treats its own faction or an ally as
/// an enemy (issue #64) — this is the single authority the scripted/random
/// policies use, so the board finally matches its described teams.
pub fn is_enemy_of(a: u32, b: u32) -> bool {
    if a == b {
        return false;
    }
    // Allied pairs are explicitly whitelisted as non-hostile.
    !matches!(
        (a, b),
        (FACTION_HAKUREI, FACTION_FOREST) | (FACTION_FOREST, FACTION_HAKUREI)
    )
}

/// The shortest walk that takes `entity` out of every declared card, or `None`
/// when it is safe where it stands or cannot get out.
pub fn dodge(view: &WorldView, entity: EntityId) -> Option<Command> {
    let me = view.entities.iter().find(|e| e.id == entity)?;
    let threatened = |c: &Coord| {
        view.declared
            .iter()
            .any(|(caster, cells)| *caster != entity && cells.contains(c))
    };
    let start = Coord::new(me.x, me.y);
    if !threatened(&start) {
        return None;
    }
    let free = |c: &Coord| {
        (0..view.width).contains(&c.x)
            && (0..view.height).contains(&c.y)
            && !view
                .entities
                .iter()
                .any(|e| e.alive && (e.x, e.y) == (c.x, c.y))
    };
    let mut paths = vec![vec![]];
    let mut seen = vec![start];
    for _ in 0..me.mp {
        let mut longer = Vec::new();
        for path in &paths {
            let at = path.last().copied().unwrap_or(start);
            for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
                let next = Coord::new(at.x + dx, at.y + dy);
                if seen.contains(&next) || !free(&next) {
                    continue;
                }
                seen.push(next);
                let mut path: Vec<Coord> = path.clone();
                path.push(next);
                if !threatened(&next) {
                    return Some(Command::Move {
                        actor: entity,
                        path,
                    });
                }
                longer.push(path);
            }
        }
        paths = longer;
    }
    None
}

/// Convenience: extract the entity ids that are enemies of `entity`.
pub fn enemies_of(view: &WorldView, entity: EntityId) -> Vec<EntityId> {
    let me = view.entities.iter().find(|e| e.id == entity);
    match me {
        Some(m) => view
            .entities
            .iter()
            .filter(|e| e.alive && is_enemy_of(m.faction, e.faction))
            .map(|e| e.id)
            .collect(),
        None => Vec::new(),
    }
}

/// Build a `Command::Move` path of length `steps` from `actor`'s position.
/// Used by the random/scripted fallbacks; the server validates legality.
pub fn simple_walk(view: &WorldView, actor: EntityId, steps: usize) -> Command {
    let me = match view.entities.iter().find(|e| e.id == actor) {
        Some(m) => m,
        None => return Command::EndTurn,
    };
    let mut path = Vec::new();
    let (mut x, mut y) = (me.x, me.y);
    for _ in 0..steps {
        if x + 1 < view.width {
            x += 1;
        } else if y + 1 < view.height {
            y += 1;
        } else {
            break;
        }
        path.push(Coord::new(x, y));
    }
    if path.is_empty() {
        Command::EndTurn
    } else {
        Command::Move { actor, path }
    }
}
