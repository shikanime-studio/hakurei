//! Deterministic enemy AI policy (server-side, same `step` seam).
//!
//! `decide` reads a `World` snapshot and returns the command the active
//! entity should issue: cast the best spellcard it can reach, else move
//! toward the nearest enemy, else end turn. Pure data → command; no actor
//! coupling, no RNG, so every battle replays identically.

use crate::world::character::{SpellEffect, is_hostile};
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

    // 1a. #227 positional staleness: a boss that has cast from THIS tile on
    //     3+ consecutive own-turns repositions even while it can still afford
    //     to cast — short fights deserve visible motion too. Deterministic:
    //     pure function of tracked state.
    let stale = world.boss_phases.contains_key(&actor)
        && world
            .cast_streaks
            .get(&actor)
            .is_some_and(|(tile, n)| *n >= 3 && Some(*tile) == world.entities.get(&actor).map(|e| e.pos));
    if stale {
        if let Some(strafe) = boss_strafe(world, actor, &enemies) {
            return strafe;
        }
    }

    // 1. Cast the best spellcard on the best in-range target — EXCEPT when
    //    the boss posture applies (#215): a hostile boss with full AP and an
    //    enemy already in cast range spends this turn repositioning every
    //    other tick so duels read as movement + pressure, not turret siege.
    if let Some(cmd) = best_spellcast(world, actor, &enemies) {
        return cmd;
    }

    // #215 repositioning posture: once this entity can no longer afford any
    // cast (AP spent this cycle) but MP remains, strafe laterally while keeping
    // an enemy inside its range band — duels read as movement + pressure
    // instead of turret sieges (wide-panel consensus).
    let min_cost = entity
        .spellcard_set
        .iter()
        .map(|c| c.ap_cost)
        .min()
        .unwrap_or(u32::MAX);
    if entity.ap < min_cost {
        if let Some(strafe) = boss_strafe(world, actor, &enemies) {
            return strafe;
        }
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
            // #215 phase urgency: a boss that has crossed thresholds leans into
            // its newest (strongest) cards instead of cheap-tie-break cycling —
            // each fired phase multiplies damage-card scores.
            let phase_mult = world
                .boss_phases
                .get(&actor)
                .map(|p| 1.0 + 0.5 * f64::from(p.fired))
                .unwrap_or(1.0);
            let score = match card.effect {
                SpellEffect::Damage(amount) => (amount as f64 * phase_mult) as i64,
                // Freeze is worth 30 on an unfrozen target, worthless on a
                // frozen one (idempotent).
                SpellEffect::Freeze if enemy_entity.is_frozen() => i64::MIN,
                SpellEffect::Freeze => 30,
                // Drain scores as damage plus the expected lifesteal value.
                SpellEffect::Drain(amount) => {
                    (amount as f64 * phase_mult) as i64 + amount.div_ceil(2) as i64
                }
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

/// #215 repositioning posture: pick a lateral strafe cell that keeps at least
/// one enemy inside the widest-range card's reach while maximizing distance
/// from the current tile (visible motion). Fires only on this entity's odd
/// phase ticks and only when an enemy is already in that range band — else it
/// returns None and normal cast/approach logic runs.
fn boss_strafe(world: &World, actor: EntityId, enemies: &[EntityId]) -> Option<Command> {
    let entity = &world.entities[&actor];
    // Every other round for THIS entity (deterministic alternation, no RNG):
    // mixing the actor id into the parity avoids the case where an entity's
    // turns always land on the same global-tick parity and it never strafes.
    let phase = world.tick.wrapping_add(actor as u64);
    if phase % 2 == 0 || entity.mp == 0 {
        return None;
    }
    let range = entity.spellcard_set.iter().map(|c| c.range).max()?;
    // An enemy must already be in the band; else closing distance matters more.
    if !enemies
        .iter()
        .any(|&e| chebyshev(entity.pos, world.entities[&e].pos) <= range)
    {
        return None;
    }

    let occupied = |c: Coord| world.occupied_by_other(c, actor);
    let bounds = (world.width, world.height);
    let reachable = reachable_cells(entity.pos, entity.mp.min(2), occupied, bounds);

    // Prefer the cell farthest from current pos that still keeps >=1 enemy
    // inside `range`; ties broken by lowest coordinate order (determinism).
    let mut best: Option<(u32, Coord)> = None;
    for cell in reachable {
        if cell == entity.pos {
            continue;
        }
        let keeps_range = enemies
            .iter()
            .any(|&e| chebyshev(cell, world.entities[&e].pos) <= range);
        if !keeps_range {
            continue;
        }
        let moved = chebyshev(entity.pos, cell) as u32;
        let candidate = (moved, cell);
        if best.is_none_or(|b| candidate > b) {
            best = Some(candidate);
        }
    }
    let (_, goal) = best?;
    let path = pathfind(entity.pos, goal, entity.mp, occupied, bounds)?;
    Some(Command::Move { actor, path })
}

#[cfg(test)]
mod strafe_tests {
    use super::decide;
    use crate::world::character::{FACTION_HAKUREI, FACTION_SDM, REIMU, REMILIA};
    use crate::world::grid::Coord;
    use crate::world::types::{Command, World};

    #[test]
    fn boss_strafes_when_enemy_in_range() {
        let mut w = World::new(16, 16);
        w.active_entity = 2;
        let _boss = w.spawn_entity(2, REMILIA, FACTION_SDM, Coord::new(9, 5));
        let _p = w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(6, 5));
        // Posture fires only once AP is too low for any card (post-cast window).
        w.entities.get_mut(&2u32).unwrap().ap = 0;
        w.tick = 1; // odd phase for actor 2
        let cmd = decide(&w, 2);
        match cmd {
            Command::Move { path, .. } => assert!(!path.is_empty(), "empty strafe path"),
            Command::ApplySpellcard { .. } => panic!("expected strafe, got cast"),
            Command::EndTurn => panic!("expected strafe, got end turn"),
        }
    }
}

#[cfg(test)]
mod strafe_live_tests {
    use super::decide;
    use crate::world::types::Command;

    #[test]
    fn sdm_scenario_boss_strafes_sometimes() {
        let sc = crate::world::scenario::find("scarlet_devil_mansion");
        let mut strafes = 0;
        for tick in 0..60u64 {
            let mut w = sc.build().expect("build sdm");
            w.tick = tick;
            w.active_entity = 2;
            // Simulate the post-cast window: AP spent, MP remains.
            w.entities.get_mut(&2u32).unwrap().ap = 0;
            let cmd = decide(&w, 2);
            if matches!(cmd, Command::Move { .. }) {
                strafes += 1;
            }
        }
        assert!(strafes > 0, "boss never strafed across 60 ticks");
    }
}
