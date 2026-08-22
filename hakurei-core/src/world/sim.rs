//! The pure, deterministic simulation core (#2, #3).
//!
//! `step` is the only function that mutates world state. It takes ownership of
//! the world, validates the command, and returns `(world, events)`. Illegal
//! commands return unchanged state + `Event::Rejected` (ADR-002 invariant).

use crate::world::character::{SpellEffect, budget_for_class, spellcards_for_class};
use crate::world::grid::{Coord, aoe_cells, chebyshev, in_bounds};
use crate::world::types::{Command, Entity, EntityId, Event, FactionId, StatusKind, World};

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
            winner: None,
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
            alive: true,
            statuses: Vec::new(),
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

    /// Whether a cell is occupied by a living combatant other than `exclude`.
    pub(crate) fn occupied_by_other(&self, cell: Coord, exclude: EntityId) -> bool {
        self.entities
            .values()
            .any(|e| e.alive && e.id != exclude && e.pos == cell)
    }

    /// The faction that eliminated all others, if the battle is decided.
    fn battle_winner(&self) -> Option<FactionId> {
        let mut factions = self
            .entities
            .values()
            .filter(|e| e.alive)
            .map(|e| e.faction)
            .collect::<Vec<_>>();
        factions.dedup();
        match factions.as_slice() {
            [winner] => Some(*winner),
            _ => None,
        }
    }
}

/// The step function — the only testable seam (#2 verbatim contract).
///
/// Deterministic: `step(seed, cmd)` always yields identical `(state, events)`.
/// Illegal command: `(state, vec![Event::Rejected])`.
pub fn step(world: World, command: Command) -> (World, Vec<Event>) {
    if world.winner.is_some() {
        return reject(world);
    }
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
    if world.turn_order.is_empty() {
        return reject(world);
    }
    let current_idx = world
        .turn_order
        .iter()
        .position(|&e| e == world.active_entity)
        .unwrap_or(0);

    // Advance to the next living entity, skipping dead ones.
    let mut next_idx = current_idx;
    let mut events = Vec::new();
    for _ in 0..world.turn_order.len() {
        next_idx = (next_idx + 1) % world.turn_order.len();
        let next_entity = world.turn_order[next_idx];
        if world.entities.get(&next_entity).is_some_and(|e| e.alive) {
            // Frozen: the entity loses its action this turn (AP/MP zeroed) and
            // the status expires.
            let frozen = world.entities[&next_entity].is_frozen();
            if frozen {
                world
                    .entities
                    .get_mut(&next_entity)
                    .unwrap()
                    .statuses
                    .clear();
                events.push(Event::StatusEnded {
                    target: next_entity,
                    status: StatusKind::Frozen,
                });
            }
            let (ap, mp) = if frozen {
                (0, 0)
            } else {
                let class = world.entities[&next_entity].class;
                budget_for_class(class)
            };
            world.entities.get_mut(&next_entity).unwrap().ap = ap;
            world.entities.get_mut(&next_entity).unwrap().mp = mp;
            world.tick += 1;
            world.active_entity = next_entity;
            events.push(Event::TurnEnded { next_entity });
            events.push(Event::TurnStarted {
                entity: next_entity,
                ap,
                mp,
            });
            return (world, events);
        }
    }
    // No living entity found: nothing can act.
    reject(world)
}

fn step_move(mut world: World, actor: EntityId, path: Vec<Coord>) -> (World, Vec<Event>) {
    // Validate: actor exists, alive, unfrozen, and it's their turn.
    let Some(entity) = world.entities.get(&actor) else {
        return reject(world);
    };
    if !entity.alive || entity.is_frozen() {
        return reject(world);
    }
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
    // current position, and never steps into a cell held by another living
    // entity.
    let mut current = entity.pos;
    for step_coord in &path {
        if !in_bounds(*step_coord, bounds) {
            return reject(world);
        }
        if chebyshev(current, *step_coord) != 1 {
            return reject(world);
        }
        if world.occupied_by_other(*step_coord, actor) {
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
                mp_cost: cost,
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
    // Validate: caster exists, alive, unfrozen, and it's their turn.
    let entity = match world.entities.get(&caster) {
        Some(e) => e,
        None => return reject(world),
    };
    if !entity.alive || entity.is_frozen() {
        return reject(world);
    }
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
        ap_cost: card_ap_cost,
    }];

    // Resolve effects on every living entity occupying an affected cell.
    let mut died: Vec<EntityId> = Vec::new();
    let mut drained: u32 = 0;
    for cell in &affected {
        for (id, entity) in world.entities.iter_mut() {
            if entity.alive && entity.pos == *cell {
                match card_effect {
                    SpellEffect::Damage(amount) => {
                        entity.hp = entity.hp.saturating_sub(amount);
                        events.push(Event::Damage {
                            target: *id,
                            amount,
                        });
                        if entity.hp == 0 {
                            entity.alive = false;
                            died.push(*id);
                        }
                    }
                    SpellEffect::Freeze => {
                        if !entity.statuses.contains(&StatusKind::Frozen) {
                            entity.statuses.push(StatusKind::Frozen);
                            events.push(Event::StatusApplied {
                                target: *id,
                                status: StatusKind::Frozen,
                            });
                        }
                    }
                    SpellEffect::Drain(amount) => {
                        // Damage now; lifesteal applies after the loop (the
                        // caster may itself sit in an affected cell).
                        entity.hp = entity.hp.saturating_sub(amount);
                        events.push(Event::Damage {
                            target: *id,
                            amount,
                        });
                        drained = drained.saturating_add(amount);
                        if entity.hp == 0 {
                            entity.alive = false;
                            died.push(*id);
                        }
                    }
                }
            }
        }
    }

    for id in died {
        events.push(Event::Died { entity: id });
    }

    // Lifesteal: the caster recovers at least half of total Drain damage,
    // capped at max HP (self-drain through AoE still nets a heal floor).
    if drained > 0 {
        let steal = drained.div_ceil(2);
        let caster_entity = world.entities.get_mut(&caster).unwrap();
        let healed = (caster_entity.max_hp - caster_entity.hp).min(steal);
        caster_entity.hp += healed;
        if healed > 0 {
            events.push(Event::Healed {
                target: caster,
                amount: healed,
            });
        }
    }

    // Battle decided: record the winner once and stop further turns.
    if let Some(winner) = world.battle_winner() {
        world.winner = Some(winner);
        events.push(Event::BattleEnded { winner });
    }

    world.tick += 1;
    events.push(Event::Stepped);
    (world, events)
}

fn reject(world: World) -> (World, Vec<Event>) {
    (world, vec![Event::Rejected])
}
