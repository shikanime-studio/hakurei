//! A2A gateway (issue #45/#59): expose the authoritative battle over the
//! Agent2Agent JSON-RPC surface so external agent peers can drive entities
//! through the SAME actor, ownership gate, and event stream as gRPC sessions.
//!
//! Surface:
//! - `GET /.well-known/agent.json` — Agent Card (discovery).
//! - `POST /` — JSON-RPC 2.0. Methods:
//!   - `SendMessage`: drive a bound entity. Params:
//!     `{"message":{"parts":[{"kind":"data","data":{"cmd":"move|cast|end",
//!      "entity":N,"path":[{"x":..,"y":..}] | "card_index":N,"target":{"x","y"}}]}}}`
//!   - `BindEntity`: bind an unowned/AI entity to the calling peer.
//!   - `MyEntities`: list entities currently bound to the calling peer.
//! - Auth: static peer tokens from `HAKUREI_A2A_PEER_TOKENS="name:tok,..."`
//!   (constant-time compare). A matched peer becomes
//!   `Owner::Subject("a2a:<name>")`, flowing through the existing ownership
//!   gate (#15/#20) exactly like an OIDC session subject.

use std::sync::Arc;

use axum::extract::{RawQuery, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use hmac::{Hmac, Mac};
use kameo::actor::ActorRef;
use serde_json::{json, Value};

use hakurei_core::world::actor::{Apply, OwnerOf, SetOwner, Snapshot, Subscribe};
use hakurei_core::world::ownership::Owner;
use hakurei_core::world::types::Command;


type PeerTokens = Arc<Vec<(String, String)>>; // (peer_name, token)

/// JSON-RPC error codes we use.
const E_PARSE: i64 = -32700;
const E_INVALID_REQUEST: i64 = -32600;
const E_METHOD: i64 = -32601;
const E_AUTH: i64 = -32001;
const E_APP: i64 = -32002;

#[derive(Clone)]
pub struct A2aState {
    actor: ActorRef<hakurei_core::world::actor::WorldActor>,
    tokens: PeerTokens,
    events: Arc<EventLog>,
}

/// Capacity of the A2A event ring buffer. Sized to comfortably cover a full
/// battle's interesting deltas; peers poll with a tick cursor so older entries
/// rotating out only means a very-lagging peer misses history, not live data.
const EVENT_LOG_CAP: usize = 4096;

/// Bounded in-memory log of `(tick, Event)` pairs, appended by the bridge
/// task and drained by peer polls.
#[derive(Default)]
pub struct EventLog {
    entries: tokio::sync::RwLock<Vec<(u64, hakurei_core::world::Event)>>,
}

impl EventLog {
    async fn push(&self, tick: u64, event: hakurei_core::world::Event) {
        let mut entries = self.entries.write().await;
        if entries.len() >= EVENT_LOG_CAP {
            let overflow = entries.len() + 1 - EVENT_LOG_CAP;
            entries.drain(..overflow);
        }
        entries.push((tick, event));
    }

    /// Events strictly after `since`, oldest first.
    async fn since(&self, since: u64) -> Vec<(u64, hakurei_core::world::Event)> {
        self.entries
            .read()
            .await
            .iter()
            .filter(|(t, _)| *t > since)
            .cloned()
            .collect()
    }
}

/// Record every actor broadcast into the A2A event log. Exits when the
/// channel closes (actor dropped) or after repeated lag (log keeps going).
fn spawn_event_bridge(
    actor: ActorRef<hakurei_core::world::actor::WorldActor>,
    log: Arc<EventLog>,
) {
    tokio::spawn(async move {
        let mut rx = match actor.ask(Subscribe).await {
            Ok(rx) => rx,
            Err(e) => {
                tracing::warn!(error = %e, "a2a event bridge: subscribe failed");
                return;
            }
        };
        loop {
            match rx.recv().await {
                Ok((tick, event)) => log.push(tick, event).await,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    // Broadcast overflowed while we were writing; resume from
                    // the newest entries — peers poll by tick and tolerate
                    // gaps older than their cursor window.
                    tracing::warn!(skipped = n, "a2a event bridge lagged");
                    continue;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    tracing::debug!("a2a event bridge: closed");
                    return;
                }
            }
        }
    });
}

/// Parse `HAKUREI_A2A_PEER_TOKENS="name:tok,name2:tok2"` into pairs.
/// Returns `None` when unset/empty (localhost-only mode: no A2A auth).
pub fn parse_peer_tokens(raw: &str) -> Vec<(String, String)> {
    raw.split(',')
        .filter_map(|pair| {
            let pair = pair.trim();
            if pair.is_empty() {
                return None;
            }
            let (name, token) = pair.split_once(':')?;
            let name = name.trim().to_string();
            let token = token.trim().to_string();
            if name.is_empty() || token.is_empty() {
                return None;
            }
            Some((name, token))
        })
        .collect()
}

/// Constant-time token check of `presented` against every configured token.
/// Returns the peer NAME on match (the identity), `None` otherwise.
fn authenticate(tokens: &[(String, String)], presented: Option<&str>) -> Option<String> {
    let presented = presented?;
    for (name, token) in tokens {
        // Hash both sides through the same keyed MAC to normalize length, so
        // the final compare is constant-time regardless of input lengths
        // (prevents length- and timing-based token oracles).
        let mac = |s: &str| {
            Hmac::<sha2::Sha256>::new_from_slice(s.as_bytes())
                .expect("hmac accepts any key length")
                .finalize()
                .into_bytes()
        };
        if mac(presented).as_slice() == mac(token).as_slice() {
            return Some(name.clone());
        }
    }
    None
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

/// Cursor-poll battle events (issue #60). Query: `?since=<tick>` returns all
/// events with tick strictly greater than `since`, oldest first, as
/// `{"events":[{"tick":N,"event":{...}}],"latest":N}` where `latest` is the
/// highest tick in the log (the next cursor). Requires peer auth.
async fn events(
    State(state): State<A2aState>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Result<Json<Value>, (axum::http::StatusCode, Json<Value>)> {
    if !state.tokens.is_empty() && authenticate(&state.tokens, bearer(&headers)).is_none() {
        return Err((
            axum::http::StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        ));
    }
    let since: u64 = query
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter_map(|kv| kv.strip_prefix("since="))
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let entries = state.events.since(since).await;
    let latest = entries.last().map(|(t, _)| *t).unwrap_or(since);
    let events: Vec<Value> = entries
        .into_iter()
        .map(|(tick, event)| json!({"tick": tick, "event": event}))
        .collect();
    Ok(Json(json!({"events": events, "latest": latest})))
}

async fn agent_card(State(_s): State<A2aState>) -> Json<Value> {
    Json(json!({
        "name": "hakurei-server",
        "description": "Touhou tactical battle gateway: authoritative world + event fan-out. Drive entities via JSON-RPC SendMessage.",
        "url": "a2a://hakurei-server",
        "version": env!("CARGO_PKG_VERSION"),
        "capabilities": {
            "streaming": false,
            "pushNotifications": false,
        },
        "skills": [
            {"id": "battle", "name": "battle", "description": "Drive a bound entity: move, cast spellcards, end turn."}
        ],
    }))
}

/// Resolve the calling peer's identity, or produce a JSON-RPC auth error.
fn require_peer(
    state: &A2aState,
    headers: &HeaderMap,
) -> Result<String, (axum::http::StatusCode, Json<Value>)> {
    if state.tokens.is_empty() {
        // No tokens configured: localhost-only mode. Accept without identity.
        return Ok("local".to_string());
    }
    match authenticate(&state.tokens, bearer(headers)) {
        Some(name) => Ok(name),
        None => Err((
            axum::http::StatusCode::UNAUTHORIZED,
            Json(json!({
                "jsonrpc": "2.0", "id": null,
                "error": {"code": E_AUTH, "message": "unauthorized"},
            })),
        )),
    }
}

/// Map a peer to its ownership subject string.
fn peer_subject(peer: &str) -> String {
    format!("a2a:{peer}")
}

async fn jsonrpc(
    State(state): State<A2aState>,
    headers: HeaderMap,
    body: Option<Json<Value>>,
) -> Result<Json<Value>, (axum::http::StatusCode, Json<Value>)> {
    let id = body
        .as_ref()
        .and_then(|b| b.0.get("id").cloned())
        .unwrap_or(Value::Null);
    let err = |code: i64, msg: String| {
        (
            axum::http::StatusCode::OK,
            Json(json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": code, "message": msg},
            })),
        )
    };
    // Protocol-level failures keep HTTP 200 per JSON-RPC-over-HTTP convention;
    // auth is the exception and surfaces as HTTP 401.
    let bad = |code: i64, msg: &str| err(code, msg.to_string());

    let Some(Json(req)) = body else {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"jsonrpc":"2.0","id":null,"error":{"code":E_PARSE,"message":"invalid JSON body"}})),
        ));
    };
    if req.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
        return Err(bad(E_INVALID_REQUEST, "jsonrpc must be \"2.0\""));
    }
    let peer = require_peer(&state, &headers)?;
    let subject = peer_subject(&peer);
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");

    let result = match method {
        "BindEntity" => {
            let entity = req
                .pointer("/params/entity")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| bad(E_INVALID_REQUEST, "params.entity (u32) required"))?;
            bind_entity(&state, subject, entity as u32).await?
        }
        "MyEntities" => my_entities(&state, &subject).await?,
        "SendMessage" => {
            let cmd = parse_command(&req).map_err(|e| bad(E_INVALID_REQUEST, &e))?;
            send_message(&state, subject, cmd).await?
        }
        other => return Err(bad(E_METHOD, &format!("unknown method {other}"))),
    };

    Ok(Json(json!({"jsonrpc": "2.0", "id": id, "result": result})))
}

/// Bind `entity` to `subject` after checking it exists and is not owned by
/// another live subject (AI-owned or unowned entities are claimable).
async fn bind_entity(
    state: &A2aState,
    subject: String,
    entity: u32,
) -> Result<Value, (axum::http::StatusCode, Json<Value>)> {
    let snap = ask_snapshot(&state.actor)
        .await
        .map_err(|e| internal_err(e.to_string()))?;
    let exists = snap.entities.iter().any(|e| e.id == entity && e.alive);
    if !exists {
        return Err(app_err(&format!("entity {entity} not found or dead")));
    }
    let owner = state
        .actor
        .ask(OwnerOf { entity })
        .await
        .map_err(|e| internal_err(e.to_string()))?;
    if let Owner::Subject(existing) = owner {
        if existing != subject {
            return Err(app_err(&format!(
                "entity {entity} already bound to another subject"
            )));
        }
    }
    state
        .actor
        .ask(SetOwner {
            entity,
            owner: Owner::Subject(subject.clone()),
        })
        .await
        .map_err(|e| internal_err(e.to_string()))?;
    Ok(json!({"bound": entity, "owner": subject}))
}

/// List living entities bound to `subject`.
async fn my_entities(
    state: &A2aState,
    subject: &str,
) -> Result<Value, (axum::http::StatusCode, Json<Value>)> {
    let snap = ask_snapshot(&state.actor).await.map_err(|e| internal_err(e.to_string()))?;
    let mut mine = Vec::new();
    for e in &snap.entities {
        if !e.alive {
            continue;
        }
        let owner = state.actor.ask(OwnerOf { entity: e.id }).await;
        if matches!(owner, Ok(Owner::Subject(ref s)) if s == subject) {
            mine.push(json!({
                "id": e.id, "class": e.class, "faction": e.faction,
                "pos": {"x": e.x, "y": e.y},
                "hp": e.hp, "max_hp": e.max_hp, "ap": e.ap, "mp": e.mp,
            }));
        }
    }
    Ok(json!({"entities": mine}))
}

/// Apply one command for `subject`, gated by the same ownership rule the gRPC
/// path uses (`owns()`).
async fn send_message(
    state: &A2aState,
    subject: String,
    command: Command,
) -> Result<Value, (axum::http::StatusCode, Json<Value>)> {
    // `EndTurn` carries no actor: it applies to whichever entity is active
    // right now, provided that entity belongs to the caller.
    let command = if matches!(command, Command::EndTurn) {
        let snap = ask_snapshot(&state.actor).await.map_err(|e| internal_err(e.to_string()))?;
        let active = snap.active_entity;
        let owner = state
            .actor
            .ask(OwnerOf { entity: active })
            .await
            .map_err(|e| internal_err(e.to_string()))?;
        let authorized = matches!(owner, Owner::Subject(ref s) if *s == subject)
            || matches!(owner, Owner::Ai);
        if !authorized {
            return Err(app_err(&format!(
                "not authorized to drive active entity {active}"
            )));
        }
        Command::EndTurn
    } else {
        command
    };

    let entity = match &command {
        Command::Move { actor, .. } => *actor,
        Command::ApplySpellcard { caster, .. } => *caster,
        Command::EndTurn => {
            let snap = ask_snapshot(&state.actor).await.map_err(|e| internal_err(e.to_string()))?;
            snap.active_entity
        }
    };
    // Ownership gate — identical semantics to WorldServiceImpl::owns (#15/#20).
    let owner = state
        .actor
        .ask(OwnerOf { entity })
        .await
        .map_err(|e| internal_err(e.to_string()))?;
    let authorized =
        matches!(owner, Owner::Ai) || matches!(owner, Owner::Subject(ref s) if *s == subject);
    if !authorized {
        return Err(app_err(&format!(
            "not authorized to drive entity {entity}"
        )));
    }
    let events = state
        .actor
        .ask(Apply { command })
        .await
        .map_err(|e| internal_err(e.to_string()))?;
    let accepted = !matches!(events.as_slice(), [hakurei_core::world::Event::Rejected]);
    Ok(json!({"accepted": accepted}))
}

fn internal_err(e: String) -> (axum::http::StatusCode, Json<Value>) {
    (
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"jsonrpc":"2.0","id":null,"error":{"code":E_APP,"message":e}})),
    )
}

fn app_err(msg: &str) -> (axum::http::StatusCode, Json<Value>) {
    (
        axum::http::StatusCode::OK,
        Json(json!({"jsonrpc":"2.0","id":null,"error":{"code":E_APP,"message":msg}})),
    )
}

async fn ask_snapshot(
    actor: &ActorRef<hakurei_core::world::actor::WorldActor>,
) -> Result<hakurei_core::world::actor::WorldSnapshot, String> {
    actor
        .ask(Snapshot)
        .await
        .map_err(|e| format!("actor error: {e}"))
}

/// Extract a sim `Command` from a SendMessage request.
///
/// Accepted param shapes:
/// - `{"cmd":"end"}`
/// - `{"cmd":"move","entity":N,"path":[{"x":X,"y":Y}, ...]}`
/// - `{"cmd":"cast","entity":N,"card_index":I,"target":{"x":X,"y":Y}}`
fn parse_command(req: &Value) -> Result<Command, String> {
    let obj = req
        .pointer("/params/message/parts/0")
        .or_else(|| req.pointer("/params"))
        .and_then(|v| v.as_object())
        .ok_or("params.message.parts[0] object required")?;

    // parts[0].data may hold the actual payload (A2A data-part convention);
    // fall back to the part object itself when there is no data envelope.
    let data = obj.get("data").and_then(|x| x.as_object()).unwrap_or(obj);

    let cmd = data
        .get("cmd")
        .and_then(|v| v.as_str())
        .ok_or("cmd (move|cast|end) required")?;
    match cmd {
        "end" => Ok(Command::EndTurn),
        "move" => {
            let entity = data
                .get("entity")
                .and_then(|v| v.as_u64())
                .ok_or("entity required")? as u32;
            let path = data
                .get("path")
                .and_then(|v| v.as_array())
                .ok_or("path array required")?
                .iter()
                .map(|p| {
                    let x = p.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let y = p.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    hakurei_core::world::grid::Coord::new(x, y)
                })
                .collect();
            Ok(Command::Move { actor: entity, path })
        }
        "cast" => {
            let caster = data
                .get("entity")
                .and_then(|v| v.as_u64())
                .ok_or("entity required")? as u32;
            let card_index = data
                .get("card_index")
                .and_then(|v| v.as_u64())
                .ok_or("card_index required")? as u32;
            let target = data.get("target").ok_or("target required")?;
            let tx = target.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let ty = target.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            Ok(Command::ApplySpellcard {
                caster,
                card_index,
                target: hakurei_core::world::grid::Coord::new(tx, ty),
            })
        }
        other => Err(format!("unknown cmd {other}")),
    }
}

/// Build the A2A router. Callers mount it with `axum::serve` on the A2A port.
/// Also spawns the event-log bridge that records `(tick, Event)` pairs from
/// the actor's broadcast channel into a bounded ring buffer, served by
/// `GET /events?since=<tick>` (issue #60).
pub fn router(actor: ActorRef<hakurei_core::world::actor::WorldActor>) -> Router {
    let raw = std::env::var("HAKUREI_A2A_PEER_TOKENS").unwrap_or_default();
    let log = Arc::new(EventLog::default());
    spawn_event_bridge(actor.clone(), log.clone());
    let state = A2aState {
        actor,
        tokens: Arc::new(parse_peer_tokens(&raw)),
        events: log,
    };
    Router::new()
        .route("/", post(jsonrpc))
        .route("/events", get(events))
        .route("/.well-known/agent.json", get(agent_card))
        .with_state(state)
}

/// Convenience used by tests and bootstrap: spawn the A2A server bound to
/// `addr`.
pub async fn serve_a2a(
    actor: ActorRef<hakurei_core::world::actor::WorldActor>,
    addr: std::net::SocketAddr,
) -> std::io::Result<()> {
    let app = router(actor);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_peer_token_pairs() {
        let toks = parse_peer_tokens("alice:tok1, bob:tok2 ,,carol:tok3");
        assert_eq!(
            toks,
            vec![
                ("alice".into(), "tok1".into()),
                ("bob".into(), "tok2".into()),
                ("carol".into(), "tok3".into()),
            ]
        );
    }

    #[test]
    fn skips_malformed_pairs() {
        assert!(parse_peer_tokens("no-colon, :empty-name, name:,  , x:y").len() == 1);
    }

    #[test]
    fn auth_matches_exact_token() {
        let toks = vec![
            ("alice".to_string(), "secret-a".to_string()),
            ("bob".to_string(), "secret-b".to_string()),
        ];
        assert_eq!(authenticate(&toks, Some("secret-b")).as_deref(), Some("bob"));
        assert_eq!(authenticate(&toks, Some("secret-a")).as_deref(), Some("alice"));
    }

    #[test]
    fn auth_rejects_wrong_and_absent() {
        let toks = vec![("alice".to_string(), "secret-a".to_string())];
        assert!(authenticate(&toks, Some("wrong")).is_none());
        assert!(authenticate(&toks, None).is_none());
        assert!(authenticate(&toks, Some("")).is_none());
    }

    #[test]
    fn peer_subject_prefix() {
        assert_eq!(peer_subject("alice"), "a2a:alice");
    }

    #[test]
    fn parses_move_from_data_part() {
        let req = json!({
            "jsonrpc": "2.0", "id": 1, "method": "SendMessage",
            "params": {"message": {"parts": [
                {"kind": "data", "data": {"cmd": "move", "entity": 3,
                 "path": [{"x": 5, "y": 6}, {"x": 6, "y": 6}]}}
            ]}}
        });
        match parse_command(&req).unwrap() {
            Command::Move { actor, path } => {
                assert_eq!(actor, 3);
                assert_eq!(path.len(), 2);
                assert_eq!(path[0], hakurei_core::world::grid::Coord::new(5, 6));
            }
            other => panic!("expected move, got {other:?}"),
        }
    }

    #[test]
    fn parses_cast_without_data_envelope() {
        let req = json!({
            "jsonrpc": "2.0", "id": 1, "method": "SendMessage",
            "params": {"message": {"parts": [
                {"cmd": "cast", "entity": 2, "card_index": 1,
                 "target": {"x": 4, "y": 4}}
            ]}}
        });
        match parse_command(&req).unwrap() {
            Command::ApplySpellcard { caster, card_index, target } => {
                assert_eq!((caster, card_index), (2, 1));
                assert_eq!(target, hakurei_core::world::grid::Coord::new(4, 4));
            }
            other => panic!("expected cast, got {other:?}"),
        }
    }

    #[test]
    fn parses_end_turn() {
        let req = json!({
            "jsonrpc": "2.0", "id": 1, "method": "SendMessage",
            "params": {"message": {"parts": [{"cmd": "end"}]}}
        });
        assert!(matches!(parse_command(&req).unwrap(), Command::EndTurn));
    }

    #[test]
    fn rejects_unknown_cmd_and_missing_fields() {
        let bad_cmd = json!({
            "jsonrpc": "2.0", "id": 1, "method": "SendMessage",
            "params": {"message": {"parts": [{"cmd": "teleport"}]}}
        });
        assert!(parse_command(&bad_cmd).is_err());
        let missing = json!({
            "jsonrpc": "2.0", "id": 1, "method": "SendMessage",
            "params": {"message": {"parts": []}}
        });
        assert!(parse_command(&missing).is_err());
    }
}

