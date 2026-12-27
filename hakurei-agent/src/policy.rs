//! Pluggable decision policies — the seam between the agent body and its "brain".
//!
//! [`DecidePolicy`] is the trait every agent brain implements. Ship three:
//! [`ScriptedPolicy`] (a self-contained baseline that approximates the server's
//! `ai::decide` over the agent's own `WorldView` — no `hakurei_core` dependency),
//! [`RandomPolicy`] (fuzz), and an LLM-backed policy behind the same trait.
//!
//! The brain is swappable; the agent body (`client.rs` + `agent.rs`) persists.
//! This is the essence of the reframe (issue #52): `hakurei-agent` is the
//! autonomous driver, and its intelligence is a pluggable module.

use rand::Rng;
use rand::seq::SliceRandom;

use crate::command::{Command, Coord, EntityId};
use crate::view::{WorldView, dodge, enemies_of, is_enemy_of, simple_walk};

/// A brain that, given the current view and the entity whose turn it is,
/// returns the command to issue.
pub trait DecidePolicy: Send + Sync {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command;
}

/// Self-contained baseline brain (no `hakurei_core` dependency).
///
/// #169 rewrite — decisions, not cadence. Each `decide` re-scores the live
/// view:
/// 1. **Blast simulation**: every (card, target-cell) pair is simulated over
///    the projected view. A cast that would hit ANY ally (damage, drain, or
///    freeze-lock) is vetoed outright — no more self-freezing Cirnos.
/// 2. **Situational selection**: candidates score by expected value — damage
///    dealt (capped at target HP) + kill bonus + freeze-on-unlocked bonus −
///    AP cost. Frozen targets refuse a second freeze.
/// 3. **Emergent retargeting**: scoring re-runs from the live view each turn,
///    so after an ally death or 1vN shift the command follows the new best
///    target instead of continuing a cadence.
/// Falls back to closing distance while MP remains; ends the turn only when
/// nothing productive exists (issue #49 contract preserved).
pub struct ScriptedPolicy;

/// Cells covered by an AoE of `shape`/`radius` cast from `origin` at `cell`.
fn blast_cells(origin: Coord, shape: u32, radius: u32, cell: Coord) -> Vec<Coord> {
    match shape {
        // Cross: target + 4 orthogonal neighbours.
        1 => vec![
            cell,
            Coord::new(cell.x + 1, cell.y),
            Coord::new(cell.x.saturating_sub(1), cell.y),
            Coord::new(cell.x, cell.y + 1),
            Coord::new(cell.x, cell.y.saturating_sub(1)),
        ],
        // Radius: Chebyshev ball.
        2 => {
            let r = radius as i32;
            let mut cells = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
            for dx in -r..=r {
                for dy in -r..=r {
                    cells.push(Coord::new(cell.x + dx, cell.y + dy));
                }
            }
            cells
        }
        // Beam: `radius` cells from next to the caster through the target,
        // rounded the way the server does.
        3 => {
            let (dx, dy) = (cell.x - origin.x, cell.y - origin.y);
            let steps = dx.abs().max(dy.abs());
            if steps == 0 {
                return vec![];
            }
            let along = |d: i32, i: i32| (2 * d.abs() * i + steps) / (2 * steps) * d.signum();
            (1..=radius as i32)
                .map(|i| Coord::new(origin.x + along(dx, i), origin.y + along(dy, i)))
                .collect()
        }
        _ => vec![cell],
    }
}

impl DecidePolicy for ScriptedPolicy {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command {
        let Some(me) = view.entities.iter().find(|e| e.id == entity && e.alive) else {
            return Command::EndTurn;
        };
        let my_pos = Coord::new(me.x, me.y);

        let mut enemies: Vec<_> = enemies_of(view, entity)
            .into_iter()
            .filter_map(|id| view.entities.iter().find(|e| e.id == id))
            .collect();
        if enemies.is_empty() {
            return Command::EndTurn;
        }
        // Kill-focus ordering: lowest HP first, nearest breaks ties.
        enemies.sort_by_key(|e| (e.hp, my_pos.cheb(&Coord::new(e.x, e.y))));

        let allies: Vec<_> = view
            .entities
            .iter()
            .filter(|e| e.alive && e.id != entity && !is_enemy_of(me.faction, e.faction))
            .collect();

        // Simulate every affordable (card, cell) candidate; keep the best EV.
        let mut best: Option<(i64, u32, Coord)> = None;
        for (idx, card) in me.spellcards.iter().enumerate() {
            if card.ap_cost > me.ap || !card.ready {
                continue;
            }
            let mut cells: Vec<Coord> = Vec::new();
            for en in &enemies {
                let ep = Coord::new(en.x, en.y);
                if my_pos.cheb(&ep) as u32 <= card.range && !cells.contains(&ep) {
                    cells.push(ep);
                }
                if card.aoe != 0 {
                    // AoE can land BETWEEN foes for multi-hits: consider the
                    // orthogonal ring around each enemy too.
                    for c in [
                        Coord::new(ep.x + 1, ep.y),
                        Coord::new(ep.x.saturating_sub(1), ep.y),
                        Coord::new(ep.x, ep.y + 1),
                        Coord::new(ep.x, ep.y.saturating_sub(1)),
                    ] {
                        if my_pos.cheb(&c) as u32 <= card.range && !cells.contains(&c) {
                            cells.push(c);
                        }
                    }
                }
            }
            for cell in cells {
                let blast = blast_cells(my_pos, card.aoe, card.aoe_radius, cell);
                // Friendly-fire veto (#169): any ally in the blast kills the
                // candidate — damage, drain, and freeze alike.
                if allies
                    .iter()
                    .any(|al| blast.contains(&Coord::new(al.x, al.y)))
                {
                    continue;
                }
                let mut score: i64 = 0;
                for &en in &enemies {
                    let ep = Coord::new(en.x, en.y);
                    if !blast.contains(&ep) {
                        continue;
                    }
                    match card.effect {
                        0 | 2 => {
                            // Damage / Drain: value the actual chunk; killing
                            // blows are worth a bonus.
                            score += i64::from(card.power.min(en.hp)) * 10;
                            if card.power >= en.hp {
                                score += 100;
                            }
                        }
                        1 => {
                            // Freeze: worthless on an already-locked target.
                            if !en.frozen {
                                score += 60;
                            }
                        }
                        _ => {}
                    }
                }
                // AP efficiency tie-break.
                score -= i64::from(card.ap_cost);
                if best.map_or(true, |(bs, _, _)| score > bs) {
                    best = Some((score, idx as u32, cell));
                }
            }
        }

        if let Some((_, card_index, target)) = best {
            return Command::ApplySpellcard {
                caster: entity,
                card_index,
                target,
            };
        }

        if let Some(way_out) = dodge(view, entity) {
            return way_out;
        }

        // Nothing safe/affordable to cast: close on the lowest-HP enemy.
        let tpos = Coord::new(enemies[0].x, enemies[0].y);
        if my_pos.cheb(&tpos) > 1 && me.mp > 0 {
            let steps = (me.mp.max(1) as usize).min(4);
            simple_walk(view, entity, steps)
        } else {
            // No productive action left (out of AP/MP, or already adjacent and
            // no castable card): conclude the turn so the sim advances to the
            // next entity and the server-side AI driver gets its `TurnStarted`.
            Command::EndTurn
        }
    }
}

/// Random fuzz policy: equal chance of moving, casting (if any enemy in range),
/// or ending turn. Excellent for stress-finding illegal-command handling and
/// unexpected sim states.
pub struct RandomPolicy;

impl DecidePolicy for RandomPolicy {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command {
        let enemies = enemies_of(view, entity);
        let me = view.entities.iter().find(|e| e.id == entity);
        let mut rng = rand::thread_rng();
        match (me, enemies.is_empty()) {
            (None, _) => Command::EndTurn,
            (_, true) => Command::EndTurn,
            (Some(m), false) => {
                let roll = rng.gen_range(0..3);
                match roll {
                    0 => simple_walk(view, entity, (m.mp.max(1) as usize).min(4)),
                    1 => {
                        let target = enemies.choose(&mut rng).copied().unwrap();
                        let tpos = view
                            .entities
                            .iter()
                            .find(|e| e.id == target)
                            .map(|e| Coord::new(e.x, e.y))
                            .unwrap_or(Coord::new(0, 0));
                        Command::ApplySpellcard {
                            caster: entity,
                            card_index: rng.gen_range(0..2),
                            target: tpos,
                        }
                    }
                    _ => Command::EndTurn,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{EntityView, SpellcardView, WorldView};

    fn card(effect: u32, ap_cost: u32, range: u32, power: u32, aoe: u32) -> SpellcardView {
        SpellcardView {
            ap_cost,
            range,
            effect,
            power,
            aoe,
            aoe_radius: 0,
            ready: true,
        }
    }

    fn unit(id: EntityId, faction: u32, x: i32, y: i32, hp: u32) -> EntityView {
        EntityView {
            id,
            faction,
            x,
            y,
            hp,
            max_hp: 100,
            ap: 10,
            mp: 4,
            alive: true,
            frozen: false,
            spellcards: vec![
                card(0, 3, 4, 10, 0), // damage
                card(1, 5, 3, 0, 1),  // freeze cross (AoE!)
            ],
        }
    }

    fn view(entities: Vec<EntityView>) -> WorldView {
        WorldView {
            tick: 1,
            active_entity: entities[0].id,
            width: 20,
            height: 20,
            winner: None,
            entities,
            declared: vec![],
        }
    }

    /// #169: whatever cast the brain issues, its blast must never cover an
    /// allied unit — even when the obvious target cell (on the foe, adjacent
    /// to an ally) would. Angled offsets that hit only foes are the expected
    /// smart behaviour.
    #[test]
    fn never_locks_an_ally_in_blast() {
        let me = EntityView {
            spellcards: vec![card(1, 5, 3, 0, 1)], // AoE freeze
            ..unit(0, 0, 2, 2, 100)
        };
        let ally = unit(1, 0, 5, 3, 40); // adjacent to the foe...
        let foe = unit(2, 2, 5, 2, 80); // ...so aiming AT the foe locks her
        let cmd = ScriptedPolicy.decide(&view(vec![me.clone(), ally.clone(), foe]), 0);
        if let Command::ApplySpellcard {
            card_index, target, ..
        } = &cmd
        {
            let card = &me.spellcards[*card_index as usize];
            let blast =
                super::blast_cells(Coord::new(me.x, me.y), card.aoe, card.aoe_radius, *target);
            assert!(
                !blast.contains(&Coord::new(ally.x, ally.y)),
                "issued cast {target:?} blasts ally at ({},{})",
                ally.x,
                ally.y
            );
        }
        // Move/EndTurn are also acceptable outcomes; the invariant above is
        // what #169 demands.
    }

    /// #169: with a low-HP enemy in range, the brain targets IT (kill focus)
    /// rather than the first/nearest card-0 cadence target.
    #[test]
    fn selects_lowest_hp_target_for_kills() {
        let me = unit(0, 0, 2, 2, 100);
        let tank = unit(1, 2, 6, 2, 100); // same distance as...
        let weak = unit(2, 2, 2, 6, 8); // ...this one, but nearly dead
        let cmd = ScriptedPolicy.decide(&view(vec![me, tank, weak]), 0);
        match cmd {
            Command::ApplySpellcard { target, .. } => {
                assert_eq!((target.x, target.y), (2, 6), "must aim at the 8-HP foe");
            }
            other => panic!("expected a cast at the killable foe, got {other:?}"),
        }
    }

    /// With nothing to cast, the brain leaves the cells of a declared card by
    /// the shortest way instead of closing in.
    #[test]
    fn walks_out_of_a_declared_card() {
        let me = EntityView {
            ap: 0,
            ..unit(0, 0, 5, 5, 100)
        };
        let mut v = view(vec![me, unit(1, 2, 9, 5, 100)]);
        let cells = blast_cells(Coord::new(9, 5), 2, 1, Coord::new(5, 5));
        v.declared = vec![(1, cells.clone())];
        let Command::Move { path, .. } = ScriptedPolicy.decide(&v, 0) else {
            panic!("must walk out");
        };
        assert_eq!(path.len(), 2);
        assert!(!cells.contains(path.last().unwrap()));
    }

    /// #169: after the weak enemy dies mid-battle, the SAME policy instance
    /// re-targets the survivor on the next decide() call — retargeting is
    /// emergent from re-scoring the live view.
    #[test]
    fn retargets_after_state_change() {
        let me = unit(0, 0, 2, 2, 100);
        let weak = unit(1, 2, 2, 6, 8);
        let cmd1 = ScriptedPolicy.decide(&view(vec![me.clone(), weak.clone()]), 0);
        let Command::ApplySpellcard { target, .. } = &cmd1 else {
            panic!("first turn should cast");
        };
        assert_eq!((target.x, target.y), (2, 6));
        // Weak foe is gone from the view (dead): the brain must now engage
        // the remaining enemy, not keep casting at the corpse's cell.
        let other = unit(2, 2, 7, 7, 90);
        let cmd2 = ScriptedPolicy.decide(&view(vec![me, other]), 0);
        match cmd2 {
            Command::ApplySpellcard { target, .. } => {
                assert_eq!(
                    (target.x, target.y),
                    (7, 7),
                    "must redirect to the living foe"
                );
            }
            Command::Move { .. } => {} // closing distance is also correct
            other => panic!("must keep acting after ally/enemy state change: {other:?}"),
        }
    }
}
