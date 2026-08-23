//! Pluggable decision policies — the seam between the harness and the "brain".
//!
//! [`DecidePolicy`] is the trait every agent brain implements. Ship three:
//! [`ScriptedPolicy`] (parity with the in-process `ai::decide`, the regression
//! baseline), [`RandomPolicy`] (fuzz), and an LLM-backed policy lives behind
//! the same trait (see the plan; not required for CI).

use hakurei_core::world::ai;
use hakurei_core::world::types::{Command, EntityId};
use hakurei_core::world::grid::Coord;
use rand::seq::SliceRandom;
use rand::Rng;

use crate::view::{WorldView, enemies_of, simple_walk};

/// A brain that, given the current view and the entity whose turn it is,
/// returns the command to issue.
pub trait DecidePolicy: Send + Sync {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command;
}

/// Parity baseline: delegate to the server's own `ai::decide` on a reconstructed
/// `World`. If the agent brain ever diverges from this on identical input, that
/// is a finding (not necessarily a bug — it is the comparison point).
pub struct ScriptedPolicy;

impl DecidePolicy for ScriptedPolicy {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command {
        ai::decide(&view.to_world(), entity)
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
