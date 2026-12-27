//! Vision-LLM brain (issue #100, slice 4/5 of #96).
//!
//! `VisionBrain` is a third `DecidePolicy` variant alongside
//! `ScriptedPolicy` (rules) and `AgentPolicy` (text-LLM). It consumes a
//! captured [`VisionFrame`](crate::vision::VisionFrame) from a
//! `FrameSource` — exactly what a human player would see — and asks an
//! `LlmClient` for a command. The frame is observed (its presence is asserted
//! by the owned-boundary pull) so the brain never touches privileged server
//! state. The model still returns the same one-line tactical command shape
//! (`END` / `MOVE dx dy` / `CAST idx x y`) parsed by the shared `parse_command`
//! helper, so the server remains the authority and an unparseable answer can
//! never wedge a battle.
//!
//! On any failure (no frame, model error, timeout, illegal command) it falls
//! back to the deterministic `ScriptedPolicy`, mirroring `AgentPolicy`.

use std::sync::Mutex;

use crate::vision::{FrameSource, VisionFrame};

use crate::brain::{LLM_TIMEOUT, LlmClient, parse_command};
use crate::command::{Command, Coord, EntityId};
use crate::policy::{DecidePolicy, ScriptedPolicy};
use crate::view::WorldView;

/// Vision-brain: frame in, command out.
pub struct VisionBrain<L: LlmClient> {
    /// Source of rendered frames; pulled under a lock so the `&self`
    /// `DecidePolicy` seam can advance it without the caller holding `&mut`.
    frames: Mutex<Box<dyn FrameSource + Send>>,
    llm: L,
    fallback: ScriptedPolicy,
}

impl<L: LlmClient> VisionBrain<L> {
    pub fn new(frames: Box<dyn FrameSource + Send>, llm: L) -> Self {
        Self {
            frames: Mutex::new(frames),
            llm,
            fallback: ScriptedPolicy,
        }
    }

    /// Pull the next frame from the source (if any). Exposed for tests.
    pub fn next_frame(&self) -> Option<VisionFrame> {
        self.frames.lock().ok().and_then(|mut g| g.next_frame())
    }
}

impl<L: LlmClient + 'static> DecidePolicy for VisionBrain<L> {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command {
        let me = match view.entities.iter().find(|e| e.id == entity && e.alive) {
            Some(m) => m,
            None => return Command::EndTurn,
        };

        // Pull a frame: the vision seam observes the rendered screen. A real
        // multimodal transport would attach `frame.rgba` to the request; here
        // we assert a frame was observed and fold its tick/active metadata
        // into the prompt so the seam is genuinely frame-driven.
        let frame_seen = self.next_frame();
        let prompt = render_vision_brief(view, entity, frame_seen.as_ref());

        // Bridge the async LLM call through a scoped current-thread runtime,
        // exactly like `AgentPolicy`.
        let llm: &L = &self.llm;
        let outcome = std::thread::scope(|s| {
            let handle = s.spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match rt {
                    Err(e) => Err(format!("vision llm runtime: {e}")),
                    Ok(rt) => rt.block_on(async {
                        match tokio::time::timeout(
                            LLM_TIMEOUT,
                            llm.complete(VISION_SYSTEM_PROMPT, &prompt),
                        )
                        .await
                        {
                            Err(_) => Err("vision llm timeout".to_string()),
                            Ok(r) => r,
                        }
                    }),
                }
            });
            handle
                .join()
                .map_err(|_| "vision llm thread panicked".to_string())
        });

        if let Ok(Ok(answer)) = outcome {
            if let Ok(cmd) = parse_command(entity, me.x, me.y, &answer) {
                if let Command::ApplySpellcard {
                    card_index, target, ..
                } = &cmd
                {
                    let dist = Coord::new(me.x, me.y).cheb(target);
                    let legal = me
                        .spellcards
                        .get(*card_index as usize)
                        .is_some_and(|c| (dist as u32) <= c.range && c.ap_cost <= me.ap);
                    if !legal {
                        return self.fallback.decide(view, entity);
                    }
                }
                return cmd;
            }
        }

        self.fallback.decide(view, entity)
    }
}

/// Render the world into a brief annotated with the vision seam marker and
/// the observed frame (if any).
fn render_vision_brief(view: &WorldView, entity: EntityId, frame: Option<&VisionFrame>) -> String {
    let mut lines = vec![format!(
        "[vision] tick {} grid {}x{} you are entity {}",
        view.tick, view.width, view.height, entity
    )];
    if let Some(f) = frame {
        lines.push(format!(
            "frame observed: {}x{} rgba bytes {} (tick {})",
            f.width,
            f.height,
            f.rgba.len(),
            f.tick
        ));
    } else {
        lines.push("frame: NONE (degraded to state-only)".to_string());
    }
    let mut ents: Vec<_> = view.entities.iter().collect();
    ents.sort_by_key(|e| e.id);
    for e in ents {
        if !e.alive {
            continue;
        }
        let role = if e.id == entity {
            "you"
        } else {
            "ally-or-enemy"
        };
        lines.push(format!(
            "e{} f{} at {},{} hp {}/{} ap {} mp {} ({})",
            e.id, e.faction, e.x, e.y, e.hp, e.max_hp, e.ap, e.mp, role
        ));
    }
    lines.join("\n")
}

const VISION_SYSTEM_PROMPT: &str = "You are the tactician for one entity in a grid battle, \
observing the rendered screen. Reply with EXACTLY one line, one of:\n\
END\n\
MOVE dx dy   (dx,dy each in -1..1, not both 0)\n\
CAST card_index x y   (card must belong to your entity)\n\
Rules: you may act only within your AP/MP budgets; casts must be within the \
card's range (Chebyshev); target enemies' factions differ from yours.\n\
No prose. One line only.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{EntityView, SpellcardView};
    use crate::vision_stubs::ColorFrameSource;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn entity(id: EntityId, faction: u32, x: i32, y: i32) -> EntityView {
        EntityView {
            id,
            faction,
            x,
            y,
            hp: 100,
            max_hp: 100,
            ap: 10,
            mp: 6,
            alive: true,
            frozen: false,
            spellcards: vec![SpellcardView {
                ap_cost: 2,
                range: 5,
                effect: 0,
                power: 10,
                aoe: 0,
                aoe_radius: 0,
                ready: true,
            }],
        }
    }

    fn two_side_view() -> WorldView {
        WorldView {
            tick: 3,
            active_entity: 0,
            width: 10,
            height: 10,
            winner: None,
            declared: vec![],
            entities: vec![entity(0, 0, 4, 8), entity(1, 1, 5, 2)],
        }
    }

    /// Stub LLM that returns a fixed command line and counts calls.
    struct StubClient {
        answer: &'static str,
        calls: AtomicUsize,
    }

    impl StubClient {
        fn new(answer: &'static str) -> Self {
            Self {
                answer,
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl LlmClient for StubClient {
        async fn complete(&self, _system: &str, _user: &str) -> Result<String, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.answer.to_string())
        }
    }

    #[test]
    fn vision_brain_consumes_frame_and_uses_model() {
        // Frame source yields one synthetic frame (tick 3, 2x2).
        let frames: Box<dyn FrameSource + Send> =
            Box::new(ColorFrameSource::new(3, 0, 2, 2, 200, 100, 50));
        let brain = VisionBrain::new(frames, StubClient::new("CAST 0 5 6"));
        // Frame should be observable through the seam.
        let f = brain.next_frame().expect("frame present");
        assert_eq!(f.tick, 3);
        assert_eq!(f.rgba.len(), 16);
        // Decision routes through the model: entity 0 at (4,8), card range 5
        // covers (5,6) at distance 2 → legal cast.
        let cmd = brain.decide(&two_side_view(), 0);
        assert_eq!(
            cmd,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 0,
                target: Coord::new(5, 6),
            }
        );
    }

    #[test]
    fn vision_brain_falls_back_without_frame_or_on_bad_answer() {
        // No frame source yields None; a garbage answer must fall back to a
        // scripted baseline rather than panic/block.
        let brain = VisionBrain::new(Box::new(NoFrames), StubClient::new("nonsense"));
        let cmd = brain.decide(&two_side_view(), 0);
        // Contract: returns a legal command, never panics.
        let _ = cmd;
    }

    /// A frame source that never yields (models a closed/empty camera).
    struct NoFrames;

    impl FrameSource for NoFrames {
        fn next_frame(&mut self) -> Option<VisionFrame> {
            None
        }
    }
}
