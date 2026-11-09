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
/// Single-command turn shape; bosses needing move+cast composites are
/// planned by [`plan_turn`] (#331).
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

    // 1a. #227 positional staleness / #343 de-saturation: a boss that has
    //     cast from THIS tile on 2+ consecutive own-turns repositions
    //     PRE-EMPTIVELY, before the sim's same-tile backstop (sim.rs zeroes
    //     income at streak >= 3) can engage. At the old `>= 3` threshold the
    //     backstop WAS the operating point — max_streak pinned 3/3 (cap) in
    //     100% of gate matches (#343): every boss ran the same
    //     cast-cast-cast-forced-move metronome. Strafing one cast early keeps
    //     the streak below the cap in normal play, so the backstop fires only
    //     when the boss is truly stuck (no MP / no in-band cell).
    //     Deterministic: pure function of tracked state.
    let stale = world.boss_phases.contains_key(&actor)
        && world.cast_streaks.get(&actor).is_some_and(|(tile, n)| {
            *n >= 2 && Some(*tile) == world.entities.get(&actor).map(|e| e.pos)
        });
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
        // #234: when starved, reposition with BOARD-AWARE scoring (dodge
        // adjacency, hold mid-range) instead of the old farthest-cell shuffle.
        // Cadence: only strafe on alternating own-turns (deterministic via
        // tick+actor parity) so the off-turns bank AP and the boss can actually
        // cast again — an every-turn strafe starves the boss of AP and stalls
        // the duel (#143 risk). The streak backstop (sim.rs ap=0) still forces
        // motion when truly stuck.
        if (world.tick.wrapping_add(actor as u64)) % 2 == 1 {
            if let Some(strafe) = boss_strafe(world, actor, &enemies) {
                return strafe;
            }
        }
    }

    // 2. #249 stance-aware approach. Telemetry (#250): approach moves cause
    //    50-65% of band transitions and leave the boss adjacent 46-55% of
    //    the fight. New rule, by situation:
    //    - An AFFORDABLE card reaches an enemy → never close; reposition on
    //      the tick+actor parity cadence (#143 discipline: every-turn strafe
    //      starves AP), bank AP on off-turns.
    //    - Some card's RANGE covers an enemy but nothing affordable reaches
    //      (starved or mismatch) → close to effective range (approach_path),
    //      not to melee: the path targets the nearest enemy and stops being
    //      taken once an affordable cast exists.
    //    - Nobody in any range → approach (unchanged behavior).
    if world.boss_phases.contains_key(&actor) {
        // #249: ENGAGED means an enemy stands within range of the CHEAPEST
        // card — the cast banking is actually building toward. Priority 1
        // already cast every affordable-reachable turn, so here the boss is
        // starved; holding is rational ONLY while the imminent cast reaches.
        // (Keying on the widest card instead made the boss a statue: 100%
        // player wins at L1.) While engaged: strafe on parity, dodge
        // adjacency on banking turns, never walk closer. Not engaged: advance
        // to the affordable band edge via boss_advance — never melee.
        let cheapest = entity
            .spellcard_set
            .iter()
            .min_by_key(|c| (c.ap_cost, c.range));
        let engaged = cheapest.is_some_and(|c| {
            enemies
                .iter()
                .any(|&e| chebyshev(entity.pos, world.entities[&e].pos) <= c.range)
        });
        // #295: phase-modulated engagement. The opening phase banks on
        // parity (classic duel). Escalated phases (fired >= 2) PRESS: on
        // parity turns they advance toward band 1-2 instead of banking —
        // the "living opponent" lunge the Cycle-11 purist asked for. MP is
        // required for any reposition; without it the boss banks.
        let phase = world
            .boss_phases
            .get(&actor)
            .map(|bp| bp.fired)
            .unwrap_or(0);
        let pressing = phase >= 2 && entity.mp > 0;
        if engaged {
            if pressing {
                if let Some(advance) = boss_advance(world, actor, &enemies, Some(2)) {
                    return advance;
                }
            }
            if (world.tick.wrapping_add(actor as u64)) % 2 == 1 {
                if let Some(strafe) = boss_strafe(world, actor, &enemies) {
                    return strafe;
                }
            }
            // #249 second half: dodge adjacency even on banking turns — a
            // player who closed into melee must not get free point-blank
            // rests while the boss saves for its next cast.
            let adjacent = enemies
                .iter()
                .any(|&e| chebyshev(entity.pos, world.entities[&e].pos) <= 1);
            if adjacent {
                if let Some(strafe) = boss_strafe(world, actor, &enemies) {
                    return strafe;
                }
            }
            return Command::EndTurn; // bank AP; never walk closer while engaged
        }
        // #249: when the boss has no affordable cast, approach the mid band
        // (Chebyshev distance 2-3) rather than walking into melee. The band is
        // the widest affordable card's range, floored at 2 so the boss never
        // parks at adjacency — mid band gives casting range while avoiding the
        // 46-55% adjacent stall (boss stands still at range 1).
        let band = entity
            .spellcard_set
            .iter()
            .filter(|c| c.ap_cost <= entity.ap)
            .map(|c| c.range)
            .max()
            .or_else(|| cheapest.map(|c| c.range))
            .map(|r| r.max(2));
        // Try the target band first; if no legal cell exists at that distance
        // (all reachable cells are closer), fall back to band-1 (still mid
        // band, one step closer) before surrendering to the generic approach_path.
        let band = band.unwrap_or(3);
        if let Some(advance) = boss_advance(world, actor, &enemies, Some(band)) {
            return advance;
        }
        if let Some(advance) = boss_advance(world, actor, &enemies, Some(band.saturating_sub(1))) {
            return advance;
        }
        // Both band attempts exhausted — fall through to generic approach
        // (pursuit pressure for non-boss entities; boss should never reach here
        // given sufficient grid space, but the fallback preserves termination).
    }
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
                // #368: AoE-aware scoring — a wide card (Radius/Cross) is
                // worth one hit per enemy actually inside its cells, minus
                // one hit per caster-faction ally caught in the blast (the
                // sim still lets allies take Damage cross-fire; only the
                // caster is opted out). A wide card is chosen when it
                // multi-hits enemies and avoided when it would shred allies.
                SpellEffect::Damage(amount) => {
                    let cells = card.aoe.cells(target, (world.width, world.height));
                    let mut hits = 0.0f64;
                    let mut friendly = 0.0f64;
                    for other in world.entities.values() {
                        if !other.alive || !cells.contains(&other.pos) {
                            continue;
                        }
                        if enemies.contains(&other.id) {
                            hits += 1.0;
                        } else if other.id != actor && other.faction == entity.faction {
                            friendly += 1.0;
                        }
                    }
                    (amount as f64 * (hits - friendly) * phase_mult) as i64
                }
                // Freeze is worth 30 on an unfrozen target, worthless on a
                // frozen one (idempotent).
                SpellEffect::Freeze if enemy_entity.is_frozen() => i64::MIN,
                SpellEffect::Freeze => 30,
                // Drain scores as damage plus the expected lifesteal value.
                SpellEffect::Drain(amount) => {
                    (amount as f64 * phase_mult) as i64 + amount.div_ceil(2) as i64
                }
                // #172: displacement scores as light utility — worth casting
                // to reposition a threatening target, but below any damage.
                SpellEffect::Push(_) | SpellEffect::Pull(_) => 10,
                // #172 slice 2: glyph scores as zone denial — moderate value,
                // strongest when the enemy has no clean answer yet.
                SpellEffect::Glyph { .. } => 15,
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

/// #249 stance-aware advance: when no affordable card reaches anyone, walk to
/// the affordable band edge — the cell whose distance to the nearest enemy
/// equals the band range (never closer than 2; never adjacency). This keeps
/// approach DPS available when the boss is pinned at the wrong range without
/// reintroducing the walk-into-melee defect.
fn boss_advance(
    world: &World,
    actor: EntityId,
    enemies: &[EntityId],
    band: Option<u32>,
) -> Option<Command> {
    let band = band?;
    let entity = &world.entities[&actor];
    if entity.mp == 0 {
        return None;
    }
    let occupied = |c: Coord| world.occupied_by_other(c, actor);
    let bounds = (world.width, world.height);
    let reachable = reachable_cells(entity.pos, entity.mp, occupied, bounds);
    let enemy_positions: Vec<Coord> = enemies.iter().map(|&e| world.entities[&e].pos).collect();

    // Best cell: distance-to-nearest-enemy closest to `band`, ties by path
    // length then coordinate order (deterministic).
    let mut best: Option<(u32, u32, Coord)> = None; // (|dist-band|, path_len, cell)
    for cell in &reachable {
        let dist = enemy_positions
            .iter()
            .map(|&e| chebyshev(*cell, e))
            .min()
            .unwrap_or(u32::MAX);
        if dist < 2 {
            continue; // never advance INTO adjacency
        }
        let cand = (
            dist.abs_diff(band),
            cell.x.abs_diff(entity.pos.x) + cell.y.abs_diff(entity.pos.y),
            *cell,
        );
        if best.is_none_or(|b| cand < b) {
            best = Some(cand);
        }
    }
    let (_, _, goal) = best?;
    pathfind(entity.pos, goal, entity.mp, occupied, bounds)
        .map(|path| Command::Move { actor, path })
}

/// #234 board-aware boss reposition: pick a tactical strafe cell instead of a
/// counter-driven one. The boss *chooses* to move for positional reasons —
/// dodge being adjacent to an enemy, hold a comfortable mid-range band, and
/// keep >=1 enemy inside its widest card's reach — rather than shuffling only
/// because a streak counter tripped.
///
/// Deterministic (no RNG): cells are scored by a composite tactical metric and
/// ties break by coordinate order, so battles replay identically. The sim-side
/// `ap = 0` staleness backstop in `sim.rs` still guarantees the boss can never
/// turret-siege; this function only makes the *voluntary* movement read as a
/// living opponent.
fn boss_strafe(world: &World, actor: EntityId, enemies: &[EntityId]) -> Option<Command> {
    let entity = &world.entities[&actor];
    if entity.mp == 0 {
        return None;
    }
    let range = entity.spellcard_set.iter().map(|c| c.range).max()?;
    // A target must be reachable in-range; if nobody is in the band yet, closing
    // distance (handled by approach_path) matters more than repositioning.
    if !enemies
        .iter()
        .any(|&e| chebyshev(entity.pos, world.entities[&e].pos) <= range)
    {
        return None;
    }

    let occupied = |c: Coord| world.occupied_by_other(c, actor);
    let bounds = (world.width, world.height);
    let reachable = reachable_cells(entity.pos, entity.mp.min(3), occupied, bounds);

    let enemy_positions: Vec<Coord> = enemies.iter().map(|&e| world.entities[&e].pos).collect();

    let mut best: Option<(i64, u32, Coord)> = None; // (score, order, cell)
    for (order, cell) in reachable.iter().enumerate() {
        if *cell == entity.pos {
            continue;
        }
        let keeps_range = enemies
            .iter()
            .any(|&e| chebyshev(*cell, world.entities[&e].pos) <= range);
        if !keeps_range {
            continue; // never leave the firing band
        }
        let nearest = enemy_positions
            .iter()
            .map(|&e| chebyshev(*cell, e))
            .min()
            .unwrap_or(u32::MAX);
        let moved = chebyshev(entity.pos, *cell) as i64;
        // Tactical score: hold the ideal firing stance (dodge adjacency, avoid
        // the out-of-range edge), with movement as a *tiebreaker only* so the
        // boss settles into a stance instead of fleeing in a loop (#143 stall risk).
        // #295: the preferred band is PHASE-MODULATED. A flat mid-band bonus
        // concentrated 57% of endgame occupancy into one solved stance (the
        // Cycle-11 purist finding). Escalated phases pull the boss closer —
        // phase 0 keeps the classic 2..=3 duel range, later phases press in —
        // so the boss's movement stays a readable pattern that CHANGES.
        let phase = world
            .boss_phases
            .get(&actor)
            .map(|bp| bp.fired)
            .unwrap_or(0);
        let (close_lo, close_hi, close_score) = match phase {
            0 => (2, 3, 20), // opening duel: classic mid range
            1 => (2, 2, 20), // phase 2: presses to 2
            _ => (1, 2, 24), // phase 3+: presses adjacent-ish, hunting
        };
        let stance = match nearest {
            0..=1 => {
                if nearest >= close_lo {
                    close_score // phase 3+ deliberately trades adjacency for pressure
                } else {
                    -50 // adjacent: dodge (still true before the hunt phase)
                }
            }
            d if (close_lo..=close_hi).contains(&d) => close_score, // preferred band
            d if d == range => 8,                                   // acceptable, at band edge
            d if d > range => -100,                                 // out of range: bad
            _ => 4, // between preferred and range: fine
        };
        let score = stance * 10 - moved; // stance dominates; small anti-stall pull
        let candidate = (score, order as u32, *cell);
        if best.is_none_or(|b| candidate > b) {
            best = Some(candidate);
        }
    }
    let (_, _, goal) = best?;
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

    #[test]
    fn boss_strafe_is_board_aware_not_arbitrary() {
        // #234: when the boss is starved (ap < min card cost) it repositions via
        // board-aware scoring — dodging adjacency and holding a mid-range firing
        // stance — instead of the old "farthest cell" shuffle. Verify a boss
        // placed adjacent to the enemy on an odd tick picks a NON-adjacent cell.
        use crate::world::character::{FACTION_HAKUREI, FACTION_SDM, REIMU, REMILIA};
        use crate::world::grid::Coord;
        use crate::world::types::BossPhases;
        use crate::world::{World, chebyshev};
        let mut w = World::new(16, 16);
        w.active_entity = 2;
        w.boss_phases.insert(
            2,
            BossPhases {
                hp_thresholds: vec![],
                cards: vec![],
                fired: 0,
            },
        );
        let _boss = w.spawn_entity(2, REMILIA, FACTION_SDM, Coord::new(8, 8));
        let _p = w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(9, 8)); // adjacent
        // Starved: cannot cast this turn, so it must reposition.
        w.entities.get_mut(&2u32).unwrap().ap = 0;
        w.entities.get_mut(&2u32).unwrap().mp = 6;
        w.tick = 1; // odd tick + actor 2 -> strafe fires on this parity
        let cmd = decide(&w, 2);
        match cmd {
            Command::Move { path, .. } => {
                assert!(!path.is_empty(), "empty strafe path");
                // The destination must not be adjacent to the enemy (dodges in).
                let dest = *path.last().unwrap();
                assert!(
                    chebyshev(dest, Coord::new(9, 8)) >= 2,
                    "board-aware strafe stayed adjacent: {dest:?}"
                );
            }
            Command::ApplySpellcard { .. } => panic!("boss cast while starved"),
            Command::EndTurn => panic!("boss ended turn instead of repositioning"),
        }
    }

    /// #368: a wide card beats a narrow one when it multi-hits enemies.
    #[test]
    fn wide_card_wins_on_multi_hit() {
        use crate::world::World;
        use crate::world::character::{
            FACTION_HAKUREI, FACTION_SDM, REIMU, REMILIA, SpellEffect, Spellcard,
        };
        use crate::world::grid::{AoeShape, Coord};
        let mut w = World::new(16, 16);
        w.active_entity = 0;
        let _p = w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(8, 5));
        let _e1 = w.spawn_entity(1, REMILIA, FACTION_SDM, Coord::new(5, 5));
        let _e2 = w.spawn_entity(2, REMILIA, FACTION_SDM, Coord::new(5, 6));
        w.entities.get_mut(&0u32).unwrap().spellcard_set = vec![
            Spellcard {
                name: "Narrow",
                ap_cost: 3,
                range: 4,
                aoe: AoeShape::Single,
                effect: SpellEffect::Damage(10),
            },
            Spellcard {
                name: "Storm",
                ap_cost: 3,
                range: 4,
                aoe: AoeShape::Cross,
                effect: SpellEffect::Damage(12),
            },
        ];
        let cmd = decide(&w, 0);
        match cmd {
            Command::ApplySpellcard { card_index, .. } => {
                assert_eq!(card_index, 1, "multi-hit Cross (24) must beat Single (10)");
            }
            other => panic!("expected a cast, got {other:?}"),
        }
    }

    /// #368: a wide card is NOT rejected when its cells include the caster —
    /// the sim resolves Damage with a caster-only opt-out, so no self penalty.
    #[test]
    fn wide_card_not_penalized_for_self_cells() {
        use crate::world::World;
        use crate::world::character::{
            FACTION_HAKUREI, FACTION_SDM, REIMU, REMILIA, SpellEffect, Spellcard,
        };
        use crate::world::grid::{AoeShape, Coord};
        let mut w = World::new(16, 16);
        w.active_entity = 0;
        let _p = w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(5, 5));
        let _e = w.spawn_entity(1, REMILIA, FACTION_SDM, Coord::new(5, 4)); // adjacent
        w.entities.get_mut(&0u32).unwrap().spellcard_set = vec![Spellcard {
            name: "Storm",
            ap_cost: 3,
            range: 2,
            aoe: AoeShape::Cross,
            effect: SpellEffect::Damage(12),
        }];
        let cmd = decide(&w, 0);
        match cmd {
            Command::ApplySpellcard { target, .. } => {
                assert_eq!(target, Coord::new(5, 4), "adjacent enemy must be castable");
            }
            other => panic!("self-in-AoE penalized the cast: {other:?}"),
        }
    }

    /// #368: a wide card LOSES when its cells would shred caster-faction
    /// allies — 2 enemy hits minus 2 ally hits scores 0, below a Single.
    #[test]
    fn wide_card_loses_when_it_would_hit_allies() {
        use crate::world::World;
        use crate::world::character::{
            FACTION_HAKUREI, FACTION_SDM, REIMU, REMILIA, SpellEffect, Spellcard,
        };
        use crate::world::grid::{AoeShape, Coord};
        let mut w = World::new(16, 16);
        w.active_entity = 0;
        let _p = w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(8, 5));
        // Allies sit on BOTH horizontal arms of every Cross aim that covers
        // both enemies, so any 2-enemy Cross aim pays 2 ally hits (net 0).
        let _a1 = w.spawn_entity(1, REIMU, FACTION_HAKUREI, Coord::new(4, 5));
        let _a2 = w.spawn_entity(2, REIMU, FACTION_HAKUREI, Coord::new(6, 5));
        let _a3 = w.spawn_entity(3, REIMU, FACTION_HAKUREI, Coord::new(4, 6));
        let _a4 = w.spawn_entity(4, REIMU, FACTION_HAKUREI, Coord::new(6, 6));
        let _e1 = w.spawn_entity(5, REMILIA, FACTION_SDM, Coord::new(5, 5));
        let _e2 = w.spawn_entity(6, REMILIA, FACTION_SDM, Coord::new(5, 6));
        w.entities.get_mut(&0u32).unwrap().spellcard_set = vec![
            Spellcard {
                name: "Narrow",
                ap_cost: 3,
                range: 4,
                aoe: AoeShape::Single,
                effect: SpellEffect::Damage(20),
            },
            Spellcard {
                name: "Storm",
                ap_cost: 3,
                range: 4,
                aoe: AoeShape::Cross,
                effect: SpellEffect::Damage(12),
            },
        ];
        let cmd = decide(&w, 0);
        match cmd {
            Command::ApplySpellcard { card_index, .. } => {
                // Every 2-enemy Cross aim nets 2x12 - 2x12 = 0; the best
                // 1-enemy Cross aim is 12; both lose to Single 20.
                assert_eq!(
                    card_index, 0,
                    "ally-shredding Cross aims must lose to Single"
                );
            }
            other => panic!("expected a cast, got {other:?}"),
        }
    }
}

/// #331 lever (a), boss-scoped: plan a WHOLE turn as a command chain.
///
/// The core policy (`decide`) stays one-command-per-call — mob turns and
/// the existing unit tests keep their shape. Bosses alone get the composite
/// shape: a deterministic reposition opener (when the #343 staleness
/// backstop or the #295 pressing posture calls for motion), THEN the best
/// cast from the post-move tile, then the caller's EndTurn. Cost model is
/// unchanged — Move spends MP, cast spends AP — so this is a pure policy
/// shape change: the wire sees the same Apply events, just more per turn.
///
/// Deterministic: pure function of the snapshot, no RNG, so battles replay
/// identically. The move is simulated by re-pointing the snapshot, not by
/// calling `step`, so planning needs no authoritative sim access.
pub fn plan_turn(world: &World, actor: EntityId) -> Vec<Command> {
    let Some(entity) = world.entities.get(&actor) else {
        return vec![Command::EndTurn];
    };
    // Non-boss entities keep the legacy one-command turn. The chain ALWAYS
    // ends in EndTurn (exactly one): the server driver advances the sim on
    // it (issue #49) — a chain without it freezes the battle, a doubled one
    // skips the next entity's turn.
    if !world.boss_phases.contains_key(&actor) {
        let command = decide(world, actor);
        return if matches!(command, Command::EndTurn) {
            vec![command]
        } else {
            vec![command, Command::EndTurn]
        };
    }

    let enemies: Vec<EntityId> = world
        .entities
        .values()
        .filter(|e| e.alive && is_hostile(entity.faction, e.faction))
        .map(|e| e.id)
        .collect();
    if enemies.is_empty() || !entity.alive || actor != world.active_entity {
        return vec![Command::EndTurn];
    }

    // Opener motion is a STRAFE (lateral, stays in the firing band — the
    // adopted #331 shape), never an advance: closing on the player every
    // casting turn is an aggression buff, not "fire and flight". Cadence
    // honours the #143 discipline (every-turn strafe starves the quarter-AP
    // income): parity-gated like the standing branches, plus the #343
    // stale-tile trigger which always outranks cadence. The boss's preferred
    // band stays phase-modulated inside `boss_strafe` (#295).
    let stale = world
        .cast_streaks
        .get(&actor)
        .is_some_and(|(tile, n)| *n >= 2 && Some(*tile) == Some(entity.pos));
    let parity = (world.tick.wrapping_add(actor as u64)) % 2 == 1;
    let wants_move = stale || (parity && entity.mp > 0);

    let mut working = world.clone();
    let mut plan: Vec<Command> = Vec::with_capacity(3);

    if wants_move {
        let opener = boss_strafe(world, actor, &enemies);
        if let Some(Command::Move { actor: moved, path }) = opener {
            if moved == actor && entity.mp >= path.len() as u32 {
                if let Some(last) = path.last() {
                    // Pre-step the move onto the working snapshot so the
                    // cast plan sees the post-move tile. The command applied
                    // to the real sim is still validated by `step` (frozen
                    // gate, MP math); a rejection there only forfeits the
                    // move — the cast below still fires from the plan's
                    // assumed tile only if the move landed, which is why the
                    // caller must abort the chain at the first rejection.
                    let moved_entity = working.entities.get_mut(&actor).expect("actor present");
                    moved_entity.pos = *last;
                    moved_entity.mp -= path.len() as u32;
                    plan.push(Command::Move {
                        actor,
                        path: path.clone(),
                    });
                }
            }
        }
    }

    // Cast plan from wherever the boss now stands (post-opener tile when
    // the opener survived its validation, otherwise the original tile).
    if let Some(cast) = best_spellcast(&working, actor, &enemies) {
        plan.push(cast);
    }

    plan.push(Command::EndTurn);
    plan
}
