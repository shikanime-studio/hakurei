//! External-agent gateway (issue #101, slice 5/5 of #96).
//!
//! Re-homes the A2A (agent-to-agent) idea at the correct layer: `hakurei-agent`
//! exposes a line-delimited JSON-RPC gateway over stdin/stdout so an *external*
//! process can attach and play through the shared `hakurei-client`. The server
//! is untouched — the gateway is just another client of `BattleClient`.
//!
//! Protocol (one JSON object per line on stdin; one JSON response per line on
//! stdout):
//!   { "op": "get_state" }                       -> { "world": <WorldView> }
//!   { "op": "apply", "cmd": { ...Command... } } -> { "accepted": bool }
//!   { "op": "end_turn" }                         -> { "accepted": bool }
//!   { "op": "subscribe" }                        -> streams { "world": ... } per frame
//! Every request receives exactly one response line (subscribe streams until
//! the battle ends or stdin closes).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio_stream::StreamExt;

use crate::client::BattleClient;
use crate::command::{Command, Coord, EntityId};
use crate::view::WorldView;

/// A gateway request line.
#[derive(Debug, Deserialize)]
struct GatewayRequest {
    op: String,
    #[serde(default)]
    cmd: Option<Value>,
}

/// A gateway response line.
#[derive(Debug, Serialize)]
struct GatewayResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    world: Option<WorldView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accepted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl GatewayResponse {
    fn state(world: WorldView) -> Self {
        GatewayResponse {
            ok: true,
            world: Some(world),
            accepted: None,
            error: None,
        }
    }
    fn accepted(accepted: bool) -> Self {
        GatewayResponse {
            ok: true,
            world: None,
            accepted: Some(accepted),
            error: None,
        }
    }
    fn error(msg: String) -> Self {
        GatewayResponse {
            ok: false,
            world: None,
            accepted: None,
            error: Some(msg),
        }
    }
}

/// Parse a `Command` from a JSON value supplied by the external driver.
/// Mirrors the wire shape the agent's own policy produces:
///   { "Move": { "actor": N, "path": [[x,y],...] } }
///   { "ApplySpellcard": { "caster": N, "card_index": N, "target": [x,y] } }
///   { "EndTurn": {} }
fn parse_command(v: &Value) -> Result<Command> {
    let obj = v
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("cmd must be an object"))?;
    if let Some(m) = obj.get("Move") {
        let actor = m
            .get("actor")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| anyhow::anyhow!("Move.actor missing"))? as EntityId;
        let path = m
            .get("path")
            .and_then(|x| x.as_array())
            .ok_or_else(|| anyhow::anyhow!("Move.path missing"))?
            .iter()
            .map(|c| {
                let arr = c
                    .as_array()
                    .ok_or_else(|| anyhow::anyhow!("path coord not [x,y]"))?;
                let x = arr
                    .get(0)
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| anyhow::anyhow!("path x"))?;
                let y = arr
                    .get(1)
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| anyhow::anyhow!("path y"))?;
                Ok(Coord::new(x as i32, y as i32))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Command::Move { actor, path })
    } else if let Some(c) = obj.get("ApplySpellcard") {
        let caster = c
            .get("caster")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| anyhow::anyhow!("ApplySpellcard.caster missing"))?
            as EntityId;
        let card_index = c
            .get("card_index")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| anyhow::anyhow!("ApplySpellcard.card_index missing"))?
            as u32;
        let t = c
            .get("target")
            .and_then(|x| x.as_array())
            .ok_or_else(|| anyhow::anyhow!("ApplySpellcard.target missing"))?;
        let tx = t
            .get(0)
            .and_then(|v| v.as_i64())
            .ok_or_else(|| anyhow::anyhow!("target x"))?;
        let ty = t
            .get(1)
            .and_then(|v| v.as_i64())
            .ok_or_else(|| anyhow::anyhow!("target y"))?;
        Ok(Command::ApplySpellcard {
            caster,
            card_index,
            target: Coord::new(tx as i32, ty as i32),
        })
    } else if obj.contains_key("EndTurn") {
        Ok(Command::EndTurn)
    } else {
        Err(anyhow::anyhow!(
            "unknown command shape; expected Move/ApplySpellcard/EndTurn"
        ))
    }
}

/// Handle a single gateway request line against `client`, returning the JSON
/// response string. `subscribe` is handled specially by the caller (it streams).
async fn handle_request(client: &mut BattleClient, req: &GatewayRequest) -> Result<String> {
    let resp = match req.op.as_str() {
        "get_state" => {
            let world = client.get_state().await.context("get_state RPC")?;
            GatewayResponse::state(WorldView::from_proto(&world))
        }
        "apply" => {
            let cmd = parse_command(req.cmd.as_ref().unwrap_or(&Value::Null))
                .map_err(|e| anyhow::anyhow!("bad cmd: {e}"))?;
            let accepted = client.apply(cmd).await.context("apply RPC")?;
            GatewayResponse::accepted(accepted)
        }
        "end_turn" => {
            let accepted = client.end_turn().await.context("end_turn RPC")?;
            GatewayResponse::accepted(accepted)
        }
        other => GatewayResponse::error(format!("unknown op: {other}")),
    };
    Ok(serde_json::to_string(&resp)?)
}

/// Run the gateway loop: read JSON request lines from `reader`, write JSON
/// response lines to `writer`. `subscribe` streams world frames until the
/// battle ends or stdin closes. The caller supplies the connected `BattleClient`.
pub async fn run_gateway<R, W>(mut client: BattleClient, reader: R, mut writer: W) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let req: GatewayRequest = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(e) => {
                let resp = GatewayResponse::error(format!("invalid JSON: {e}"));
                let _ = writer
                    .write_all(serde_json::to_string(&resp)?.as_bytes())
                    .await;
                let _ = writer.write_all(b"\n").await;
                continue;
            }
        };
        if req.op == "subscribe" {
            // Stream world frames until the battle ends or stdin closes.
            let mut sub = client.subscribe().await.context("subscribe RPC")?;
            while let Some(frame) = sub.next().await {
                match frame {
                    Ok(world) => {
                        let resp = GatewayResponse::state(WorldView::from_proto(&world));
                        let _ = writer
                            .write_all(serde_json::to_string(&resp)?.as_bytes())
                            .await;
                        let _ = writer.write_all(b"\n").await;
                        if world.winner.is_some() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            continue;
        }
        let resp = handle_request(&mut client, &req).await?;
        writer.write_all(resp.as_bytes()).await?;
        writer.write_all(b"\n").await?;
    }
    Ok(())
}
