//! Deterministic enemy AI policy (server-side, same `step` seam).
//!
//! `decide` reads a `World` snapshot and returns the command the active
//! entity should issue: cast the best spellcard it can reach, else move
//! toward the nearest enemy, else end turn. Pure data → command; no actor
//! coupling, no RNG, so every battle replays identically.

use crate::world::character::{is_hostile, SpellEffect};
use crate::world::grid::{Coord, chebyshev, pathfind, reachable_cells};
use crate::world::types::{Command, EntityId, World};

/// Choose the command for `actor` (must be the world's active entity).
///
/// Priority: kill/freeze in range → approach the nearest enemy → end turn.
pub fn decide(world: &World, actor: EntityId) -> Command {
    let Some(entity) = world.entities.get(&actor) else {
        return Command::EndTurn;
    };
    if !entity.alive || actor != world.active_entity {
        return Command::EndTurn;
    }

    let enemies: Vec<EntityId> = world
        .entities
        .values()
        .filter(|e| e.alive && is_hostile(entity.faction, e.faction))
        .map(|e| e.id)
        .collect();
    if enemies.is_empty() {
        return Command::EndTurn;
    }

    // 1. Cast the best spellcard on the best in-range target.
    if let Some(cmd) = best_spellcast(world, actor, &enemies) {
        return cmd;
    }

    // 2. Approach the nearest enemy while MP allows (movement stays
    // nearest-target: focus-fire on movement caused L7 SDM pursuit stalls —
    // see issue #143; casting focus-fire is handled in best_spellcast).
    if let Some(path) = approach_path(world, actor, &enemies, entity.mp) {
        return Command::Move { actor, path };
    }

    Command::EndTurn
}

/// Highest-scoring legal spellcast: damage amount, then freeze (only on an
/// unfrozen target), then cheaper casts win ties.
fn best_spellcast(world: &World, actor: EntityId, enemies: &[EntityId]) -> Option<Command> {
    let entity = &world.entities[&actor];
    let mut best: Option<(i64, u32, u32, Coord)> = None; // (score, -ap, index, target)

    for (index, card) in entity.spellcard_set.iter().enumerate() {
        if card.ap_cost > entity.ap {
            continue;
        }
        // Issue #143: among in-range enemies, prefer the lowest-HP target so
        // damage concentrates and battles resolve decisively (more kills,
        // more lead changes). Movement still uses nearest-target to avoid the
        // pursuit stalls that lowest-HP chase introduced at L7 SDM.
        let mut in_range: Vec<EntityId> = enemies
            .iter()
            .copied()
            .filter(|&e| chebyshev(entity.pos, world.entities[&e].pos) <= card.range)
            .collect();
        in_range.sort_by_key(|&e| world.entities[&e].hp);
        for &enemy in &in_range {
            let target = world.entities[&enemy].pos;
            let enemy_entity = &world.entities[&enemy];
            let score = match card.effect {
                SpellEffect::Damage(amount) => amount as i64,
                // Freeze is worth 30 on an unfrozen target, worthless on a
                // frozen one (idempotent).
                SpellEffect::Freeze if enemy_entity.is_frozen() => i64::MIN,
                SpellEffect::Freeze => 30,
                // Drain scores as damage plus the expected lifesteal value.
                SpellEffect::Drain(amount) => amount as i64 + amount.div_ceil(2) as i64,
            };
            let candidate = (score, u32::MAX - card.ap_cost, index as u32, target);
            if best.is_none_or(|b| candidate > b) {
                best = Some(candidate);
            }
        }
    }

    best.map(|(_, _, index, target)| Command::ApplySpellcard {
        caster: actor,
        card_index: index,
        target,
    })
}

/// Shortest path toward the nearest enemy, bounded by `mp` budget.
fn approach_path(
    world: &World,
    actor: EntityId,
    enemies: &[EntityId],
    mp: u32,
) -> Option<Vec<Coord>> {
    let entity = &world.entities[&actor];
    let bounds = (world.width, world.height);
    let enemy_positions: Vec<Coord> = enemies.iter().map(|&e| world.entities[&e].pos).collect();

    // Approach greedily: pick the reachable cell minimizing distance to any
    // enemy, prefer standing adjacent (dist 1). Nearest-target movement is
    // kept (not lowest-HP) because lowest-HP pursuit caused L7 SDM stalls —
    // focus-fire is applied at cast time instead (issue #143).
    let occupied = |c: Coord| world.occupied_by_other(c, actor);
    let reachable = reachable_cells(entity.pos, mp, occupied, bounds);

    let mut best_cell: Option<(u32, usize, Coord)> = None; // (dist, order, cell)
    for (order, cell) in reachable.iter().enumerate() {
        if *cell == entity.pos {
            continue;
        }
        let dist = enemy_positions
            .iter()
            .map(|&e| chebyshev(*cell, e))
            .min()
            .unwrap_or(u32::MAX);
        let candidate = (dist, order, *cell);
        if best_cell.is_none_or(|b| candidate < b) {
            best_cell = Some(candidate);
        }
    }

    let (_, _, goal) = best_cell?;
    pathfind(entity.pos, goal, mp, occupied, bounds)
}
