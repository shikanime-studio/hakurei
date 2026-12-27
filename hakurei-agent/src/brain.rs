//! LLM-backed brain behind the [`DecidePolicy`](crate::policy::DecidePolicy)
//! seam — the "advanced" policy named by issue #47.
//!
//! Architecture:
//! - [`LlmClient`] is the transport trait (one async call: prompt → text) so
//!   tests can stub the model without network access.
//! - [`OpenAiCompatClient`] is an OpenAI-compatible implementation
//!   (`POST {base_url}/chat/completions`). Key, model, and base URL come only
//!   from the environment (`HAKUREI_AGENT_API_KEY`, `HAKUREI_AGENT_MODEL`,
//!   `HAKUREI_AGENT_BASE_URL`) — no secrets in code, config, or logs.
//! - [`AgentPolicy`] renders the [`WorldView`] into a compact tactical brief,
//!   asks the model for ONE command line, parses it, and falls back to
//!   [`ScriptedPolicy`](crate::policy::ScriptedPolicy) on any failure (missing
//!   key, HTTP error, timeout, unparseable answer, illegal command). The
//!   server remains the authority; a malformed suggestion can never wedge a
//!   battle.

use std::time::Duration;

use serde::Deserialize;

use crate::command::{Command, Coord, EntityId};
use crate::policy::{DecidePolicy, ScriptedPolicy};
use crate::view::WorldView;

/// How long a single model call may take before we fall back.
pub const LLM_TIMEOUT: Duration = Duration::from_secs(10);

/// Transport seam: render a prompt, return the model's completion text.
///
/// Kept tiny and object-safe so tests (and future transports) can stub it.
#[allow(async_fn_in_trait)]
pub trait LlmClient: Send + Sync {
    async fn complete(&self, system: &str, user: &str) -> Result<String, String>;
}

/// Environment-sourced configuration for the OpenAI-compatible client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
}

impl LlmConfig {
    /// Read configuration from the environment. Returns `Err` naming the
    /// missing variable when unset/empty — callers treat this as "LLM brain
    /// unavailable" and fall back rather than failing the run.
    pub fn from_env() -> Result<Self, String> {
        let api_key = std::env::var("HAKUREI_AGENT_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| "HAKUREI_AGENT_API_KEY not set".to_string())?;
        let model = std::env::var("HAKUREI_AGENT_MODEL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "gpt-4o-mini".to_string());
        let base_url = std::env::var("HAKUREI_AGENT_BASE_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
        Ok(Self {
            api_key,
            model,
            base_url,
        })
    }
}

/// Minimal OpenAI-compatible chat-completions client.
pub struct OpenAiCompatClient {
    cfg: LlmConfig,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: Option<String>,
}

impl OpenAiCompatClient {
    pub fn new(cfg: LlmConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(LLM_TIMEOUT)
            .build()
            .map_err(|e| format!("http client: {e}"))?;
        Ok(Self { cfg, http })
    }
}

impl LlmClient for OpenAiCompatClient {
    async fn complete(&self, system: &str, user: &str) -> Result<String, String> {
        let url = format!(
            "{}/chat/completions",
            self.cfg.base_url.trim_end_matches('/')
        );
        let body = serde_json::json!({
            "model": self.cfg.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "temperature": 0,
            "max_tokens": 64,
        });
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.cfg.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("request: {e}"))?;
        if !resp.status().is_success() {
            // Status only — never log bodies: they can echo request metadata.
            return Err(format!("http {}", resp.status()));
        }
        let parsed: ChatResponse = resp.json().await.map_err(|e| format!("decode: {e}"))?;
        parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| "empty completion".to_string())
    }
}

/// The LLM-backed brain. Falls back to [`ScriptedPolicy`] whenever the model
/// is unavailable or answers something unusable, so an agent configured with
/// this brain always produces a legal attempt every turn.
pub struct AgentPolicy<L: LlmClient> {
    llm: L,
    fallback: ScriptedPolicy,
}

impl<L: LlmClient> AgentPolicy<L> {
    pub fn new(llm: L) -> Self {
        Self {
            llm,
            fallback: ScriptedPolicy,
        }
    }
}

/// Render the world into a short tactical brief. Deterministic ordering
/// (entity id ascending) keeps prompts stable for caching/replay.
fn render_view(view: &WorldView, entity: EntityId) -> String {
    let mut lines = vec![format!(
        "tick {} grid {}x{} you are entity {}",
        view.tick, view.width, view.height, entity
    )];
    for (caster, cells) in &view.declared {
        let cells: Vec<_> = cells.iter().map(|c| format!("{},{}", c.x, c.y)).collect();
        lines.push(format!(
            "e{caster} will hit these cells when its next turn starts: {}",
            cells.join(" ")
        ));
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

/// Parse one command line from the model. Accepted shapes:
/// `END`, `ENDTURN`, `MOVE dx dy` (single step, Chebyshev-adjacent),
/// `CAST <card_index> <x> <y>`. Anything else is an error.
pub(crate) fn parse_command(
    entity: EntityId,
    me_x: i32,
    me_y: i32,
    raw: &str,
) -> Result<Command, String> {
    let text = raw.trim().to_ascii_uppercase();
    let mut parts = text.split_whitespace();
    match parts.next() {
        Some("END") | Some("ENDTURN") => Ok(Command::EndTurn),
        Some("MOVE") => {
            let dx: i32 = parts
                .next()
                .ok_or("MOVE needs dx dy")?
                .parse()
                .map_err(|_| "bad dx")?;
            let dy: i32 = parts
                .next()
                .ok_or("MOVE needs dx dy")?
                .parse()
                .map_err(|_| "bad dy")?;
            if dx.abs() > 1 || dy.abs() > 1 || (dx == 0 && dy == 0) {
                return Err("MOVE step must be one adjacent cell".into());
            }
            Ok(Command::Move {
                actor: entity,
                path: vec![Coord::new(me_x + dx, me_y + dy)],
            })
        }
        Some("CAST") => {
            let idx: u32 = parts
                .next()
                .ok_or("CAST needs card_index x y")?
                .parse()
                .map_err(|_| "bad card_index")?;
            let x: i32 = parts
                .next()
                .ok_or("CAST needs card_index x y")?
                .parse()
                .map_err(|_| "bad x")?;
            let y: i32 = parts
                .next()
                .ok_or("CAST needs card_index x y")?
                .parse()
                .map_err(|_| "bad y")?;
            Ok(Command::ApplySpellcard {
                caster: entity,
                card_index: idx,
                target: Coord::new(x, y),
            })
        }
        _ => Err(format!("unrecognized command in {raw:?}")),
    }
}

const SYSTEM_PROMPT: &str = "You are the tactician for one entity in a grid battle. \
Reply with EXACTLY one line, one of:\n\
END\n\
MOVE dx dy   (dx,dy each in -1..1, not both 0)\n\
CAST card_index x y   (card must belong to your entity)\n\
Rules: you may act only within your AP/MP budgets; casts must be within the \
card's range (Chebyshev); target enemies' factions differ from yours.\n\
No prose. One line only.";

impl<L: LlmClient + 'static> DecidePolicy for AgentPolicy<L> {
    fn decide(&self, view: &WorldView, entity: EntityId) -> Command {
        let me = match view.entities.iter().find(|e| e.id == entity && e.alive) {
            Some(m) => m,
            None => return Command::EndTurn,
        };

        // Ask the model synchronously from this sync seam, bounded by
        // LLM_TIMEOUT. run_agent drives us inside a tokio worker, so bridge
        // through a dedicated short-lived runtime on a scoped thread instead
        // of nesting an executor in the caller's.
        let llm = &self.llm;
        let user_prompt = render_view(view, entity);
        let outcome = std::thread::scope(|s| {
            let handle = s.spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match rt {
                    Err(e) => Err(format!("llm runtime: {e}")),
                    Ok(rt) => rt.block_on(async {
                        match tokio::time::timeout(
                            LLM_TIMEOUT,
                            llm.complete(SYSTEM_PROMPT, &user_prompt),
                        )
                        .await
                        {
                            Err(_) => Err("llm timeout".to_string()),
                            Ok(r) => r,
                        }
                    }),
                }
            });
            handle.join().map_err(|_| "llm thread panicked".to_string())
        });

        if let Ok(Ok(answer)) = outcome {
            if let Ok(cmd) = parse_command(entity, me.x, me.y, &answer) {
                // Sanity gate: never cast a card index the entity doesn't own,
                // one that is out of range, or one it cannot afford.
                if let Command::ApplySpellcard {
                    card_index, target, ..
                } = &cmd
                {
                    let dist = Coord::new(me.x, me.y).cheb(target);
                    let legal = me
                        .spellcards
                        .get(*card_index as usize)
                        .is_some_and(|c| (dist as u32) <= c.range && c.ap_cost <= me.ap && c.ready);
                    if !legal {
                        return self.fallback.decide(view, entity);
                    }
                }
                return cmd;
            }
        }

        // Any failure (no key handled earlier, HTTP error, timeout, bad parse,
        // illegal cast) degrades to the deterministic baseline.
        self.fallback.decide(view, entity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{EntityView, SpellcardView};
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
            tick: 1,
            active_entity: 0,
            width: 10,
            height: 10,
            winner: None,
            declared: vec![],
            entities: vec![entity(0, 0, 4, 8), entity(1, 1, 5, 2)],
        }
    }

    /// Stub that answers a fixed line; counts calls.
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

    /// Always-failing stub: exercises every fallback path.
    struct FailingClient;

    impl LlmClient for FailingClient {
        async fn complete(&self, _: &str, _: &str) -> Result<String, String> {
            Err("http 500".to_string())
        }
    }

    #[test]
    fn parse_end() {
        assert_eq!(parse_command(7, 3, 3, "END").unwrap(), Command::EndTurn);
        assert_eq!(
            parse_command(7, 3, 3, "  endturn \n").unwrap(),
            Command::EndTurn
        );
    }

    #[test]
    fn parse_move_adjacent() {
        let cmd = parse_command(7, 4, 4, "MOVE -1 0").unwrap();
        match cmd {
            Command::Move { actor, path } => {
                assert_eq!(actor, 7);
                assert_eq!(path, vec![Coord::new(3, 4)]);
            }
            other => panic!("expected move, got {other:?}"),
        }
    }

    #[test]
    fn parse_rejects_non_adjacent_and_zero_step() {
        assert!(parse_command(7, 4, 4, "MOVE 2 0").is_err());
        assert!(parse_command(7, 4, 4, "MOVE 0 0").is_err());
    }

    #[test]
    fn parse_cast() {
        let cmd = parse_command(9, 0, 0, "CAST 1 3 4").unwrap();
        assert_eq!(
            cmd,
            Command::ApplySpellcard {
                caster: 9,
                card_index: 1,
                target: Coord::new(3, 4),
            }
        );
    }

    #[test]
    fn parse_garbage_is_error() {
        assert!(parse_command(1, 0, 0, "please win the game").is_err());
        assert!(parse_command(1, 0, 0, "").is_err());
    }

    #[test]
    fn agent_policy_uses_model_answer() {
        let policy = AgentPolicy::new(StubClient::new("CAST 0 5 6"));
        // Entity 0 at (4,8): card range 5 covers (5,6) at distance 2.
        let cmd = policy.decide(&two_side_view(), 0);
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
    fn illegal_cast_falls_back() {
        let policy = AgentPolicy::new(StubClient::new("CAST 5 5 2")); // no card 5
        let cmd = policy.decide(&two_side_view(), 0);
        // Baseline for this view: scripted policy acts deterministically.
        assert_ne!(
            cmd,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 5,
                target: Coord::new(5, 2)
            }
        );
    }

    #[test]
    fn llm_failure_falls_back_without_panic() {
        let policy = AgentPolicy::new(FailingClient);
        let cmd = policy.decide(&two_side_view(), 0);
        // Any legal baseline command is acceptable — the contract is only
        // that it returns one instead of panicking or blocking forever.
        let _ = cmd;
    }

    #[test]
    fn config_from_env_missing_key_names_variable() {
        // The test process must not have the key set (CI/local default).
        unsafe { std::env::remove_var("HAKUREI_AGENT_API_KEY") };
        let err = LlmConfig::from_env().unwrap_err();
        assert!(err.contains("HAKUREI_AGENT_API_KEY"));
    }
}
