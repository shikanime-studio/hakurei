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
use crate::view::{WorldView, enemies_of, simple_walk};

/// A brain that, given the current view and the entity whose turn it is,
/// returns the command to issue.
pub trait DecidePolicy: Send + Sync {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command;
}

/// Spellcard cast range (Chebyshev). Mirrors the server's spellcard radius so the
/// scripted brain casts when an enemy is genuinely in range.
const CAST_RANGE: i32 = 3;

/// Self-contained baseline brain (no `hakurei_core` dependency).
///
/// Behaviour: if an enemy is within `CAST_RANGE`, cast at the nearest one;
/// otherwise step toward the nearest living enemy (bounded by current MP, a
/// rough movement budget); always end the turn afterward. This approximates the
/// server's in-process `ai::decide` over the agent's own view — parity is a
/// guiding intent, but the agent brain is intentionally independent (it is an
/// alternative driver, not a copy).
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

        if dist <= CAST_RANGE {
            Command::ApplySpellcard {
                caster: entity,
                card_index: 0,
                target: tpos,
            }
        } else {
            // Walk toward the target, capped by a rough movement budget (MP).
            let steps = (me.mp.max(1) as usize).min(4);
            simple_walk(view, entity, steps)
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
