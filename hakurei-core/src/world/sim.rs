//! The pure, deterministic simulation core (#2, #3).
//!
//! `step` is the only function that mutates world state. It takes ownership of
//! the world, validates the command, and returns `(world, events)`. Illegal
//! commands return unchanged state + `Event::Rejected` (ADR-002 invariant).

use crate::world::character::{SpellEffect, budget_for_class, spellcards_for_class};
use crate::world::grid::{Coord, aoe_cells, chebyshev, in_bounds};
use crate::world::types::{Command, Entity, EntityId, Event, StatusKind, World};

impl World {
    /// Create an empty world with the given grid dimensions.
    pub fn new(width: i32, height: i32) -> Self {
        World {
            tick: 0,
            entities: Default::default(),
            turn_order: Vec::new(),
            active_entity: 0,
            width,
            height,
        }
    }

    /// Spawn a combatant at the given position with class-appropriate budgets.
    pub fn spawn_entity(
        &mut self,
        id: EntityId,
        class: crate::world::character::ClassId,
        faction: crate::world::types::FactionId,
        pos: Coord,
    ) -> &mut Entity {
        let (ap, mp) = budget_for_class(class);
        let entity = Entity {
            id,
            class,
            faction,
            pos,
            hp: 100,
            max_hp: 100,
            ap,
            mp,
            spellcard_set: spellcards_for_class(class),
        };
        self.entities.insert(id, entity);
        self.turn_order.push(id);
        if self.turn_order.len() == 1 {
            self.active_entity = id;
        }
        self.entities.get_mut(&id).unwrap()
    }

    /// Returns the grid bounds as (width, height).
    fn bounds(&self) -> (i32, i32) {
        (self.width, self.height)
    }
}

/// The step function — the only testable seam (#2 verbatim contract).
///
/// Deterministic: `step(seed, cmd)` always yields identical `(state, events)`.
/// Illegal command: `(state, vec![Event::Rejected])`.
pub fn step(world: World, command: Command) -> (World, Vec<Event>) {
    match command {
        Command::EndTurn => step_end_turn(world),
        Command::Move { actor, path } => step_move(world, actor, path),
        Command::ApplySpellcard {
            caster,
            card_index,
            target,
        } => step_spellcard(world, caster, card_index, target),
    }
}

fn step_end_turn(mut world: World) -> (World, Vec<Event>) {
    // Advance turn order cyclically.
    if world.turn_order.is_empty() {
        return (world, vec![Event::Rejected]);
    }
    let current_idx = world
        .turn_order
        .iter()
        .position(|&e| e == world.active_entity)
        .unwrap_or(0);
    let next_idx = (current_idx + 1) % world.turn_order.len();
    let next_entity = world.turn_order[next_idx];

    // Reset AP/MP for the next entity.
    if let Some(entity) = world.entities.get_mut(&next_entity) {
        let (ap, mp) = budget_for_class(entity.class);
        entity.ap = ap;
        entity.mp = mp;
    }

    world.tick += 1;
    world.active_entity = next_entity;
    (world, vec![Event::TurnEnded { next_entity }])
}

fn step_move(mut world: World, actor: EntityId, path: Vec<Coord>) -> (World, Vec<Event>) {
    // Validate: actor exists and it's their turn.
    let Some(entity) = world.entities.get(&actor) else {
        return reject(world);
    };
    if actor != world.active_entity {
        return reject(world);
    }
    let bounds = world.bounds();

    // Empty path is a no-op reject.
    if path.is_empty() {
        return reject(world);
    }

    // MP cost = number of steps (path length).
    let cost = path.len() as u32;
    if entity.mp < cost {
        return reject(world);
    }

    // Validate each step: adjacent (Chebyshev ≤ 1), in bounds, starts from
    // current position.
    let mut current = entity.pos;
    for step_coord in &path {
        if !in_bounds(*step_coord, bounds) {
            return reject(world);
        }
        let dist = chebyshev(current, *step_coord);
        if dist != 1 {
            return reject(world);
        }
        current = *step_coord;
    }

    // Apply: deduct MP, move entity.
    let from = entity.pos;
    let entity = world.entities.get_mut(&actor).unwrap();
    entity.mp -= cost;
    entity.pos = *path.last().unwrap();
    world.tick += 1;
    (
        world,
        vec![
            Event::Moved {
                actor,
                from,
                to: *path.last().unwrap(),
            },
            Event::Stepped,
        ],
    )
}

fn step_spellcard(
    mut world: World,
    caster: EntityId,
    card_index: u32,
    target: Coord,
) -> (World, Vec<Event>) {
    // Validate: caster exists and it's their turn.
    let entity = match world.entities.get(&caster) {
        Some(e) => e,
        None => return reject(world),
    };
    if caster != world.active_entity {
        return reject(world);
    }

    // Validate: card index in range.
    let Some(card) = entity.spellcard_set.get(card_index as usize) else {
        return reject(world);
    };

    // Validate: caster has enough AP.
    if entity.ap < card.ap_cost {
        return reject(world);
    }

    // Validate: target is in range (Chebyshev from caster position).
    let bounds = world.bounds();
    if !in_bounds(target, bounds) {
        return reject(world);
    }
    let dist = chebyshev(entity.pos, target);
    if dist > card.range {
        return reject(world);
    }

    // Copy card data so we can release the immutable borrow before mutating.
    let card_ap_cost = card.ap_cost;
    let card_effect = card.effect;

    // Compute AoE cells (immutable snapshot of the target shape).
    let affected = aoe_cells(target, card.aoe, bounds);

    // Apply: deduct AP from caster.
    world.entities.get_mut(&caster).unwrap().ap -= card_ap_cost;

    let mut events = vec![Event::SpellCast {
        caster,
        card: card_index,
        target,
    }];

    // Resolve effects on every entity occupying an affected cell.
    for cell in &affected {
        for (id, entity) in world.entities.iter_mut() {
            if entity.pos == *cell {
                match card_effect {
                    SpellEffect::Damage(amount) => {
                        entity.hp = entity.hp.saturating_sub(amount);
                        events.push(Event::Damage {
                            target: *id,
                            amount,
                        });
                    }
                    SpellEffect::Freeze => {
                        events.push(Event::StatusApplied {
                            target: *id,
                            status: StatusKind::Frozen,
                        });
                    }
                }
            }
        }
    }

    world.tick += 1;
    events.push(Event::Stepped);
    (world, events)
}

fn reject(world: World) -> (World, Vec<Event>) {
    (world, vec![Event::Rejected])
}
