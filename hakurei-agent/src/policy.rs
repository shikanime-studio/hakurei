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

use rand::seq::SliceRandom;
use rand::Rng;

use crate::command::{Command, Coord, EntityId};
use crate::view::{enemies_of, simple_walk, WorldView};

/// A brain that, given the current view and the entity whose turn it is,
/// returns the command to issue.
pub trait DecidePolicy: Send + Sync {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command;
}

/// Self-contained baseline brain (no `hakurei_core` dependency).
///
/// Behaviour: if a castable spellcard reaches an enemy, cast the best one
/// (cheapest valid card that lands in range, mirroring the server's
/// `best_spellcast`); otherwise step toward the nearest living enemy (bounded
/// by current MP); when no productive action remains, end the turn so the sim
/// advances and the server-side AI driver receives its `TurnStarted` (issue
/// #49). The cast path now uses the entity's projected `spellcards` so it only
/// ever issues cards the sim will accept.
pub struct ScriptedPolicy;

impl DecidePolicy for ScriptedPolicy {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command {
        let me = match view.entities.iter().find(|e| e.id == entity && e.alive) {
            Some(m) => m,
            None => return Command::EndTurn,
        };
        let my_pos = Coord::new(me.x, me.y);

        // Nearest living enemy by Chebyshev distance.
        let mut enemies: Vec<_> = enemies_of(view, entity)
            .into_iter()
            .filter_map(|id| view.entities.iter().find(|e| e.id == id))
            .collect();
        if enemies.is_empty() {
            return Command::EndTurn;
        }
        enemies.sort_by_key(|e| my_pos.cheb(&Coord::new(e.x, e.y)));
        let target = enemies[0];
        let tpos = Coord::new(target.x, target.y);
        let dist = my_pos.cheb(&tpos);

        // Pick the best castable card: a valid (ap_cost <= ap) spell whose
        // range covers the target. Mirrors hakurei_core::world::ai::best_spellcast
        // (cheapest card, smallest index tie-break) over the projected view.
        let best_spellcast = me
            .spellcards
            .iter()
            .enumerate()
            .filter(|(_, c)| c.ap_cost <= me.ap && (dist as u32) <= c.range)
            .min_by_key(|(idx, c)| (c.ap_cost, *idx))
            .map(|(idx, _)| idx as u32);

        if let Some(card_index) = best_spellcast {
            Command::ApplySpellcard {
                caster: entity,
                card_index,
                target: tpos,
            }
        } else if dist > 1 && me.mp > 0 {
            // Walk toward the target, capped by a rough movement budget (MP).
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
