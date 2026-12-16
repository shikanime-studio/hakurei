//! Reusable gRPC client wrapper around `BattleService`.
//!
//! Mirrors the connect/subscribe/act flow from the `critic.rs` live harness,
//! generalized so the agent loop and the match-runner can share it. Connect is
//! graceful: it returns `Err` (no panic) when no server is reachable (PR #46
//! skip discipline) rather than panicking.
//!
//! The gRPC types now come from the shared `hakurei-client` crate (issue #96/
//! #98) — one vendored `world.proto` for the whole project, not a per-crate
//! copy. `hakurei-agent` still carries no dependency on `hakurei-server` /
//! `hakurei-core`.

use crate::command::Command;
use anyhow::{Context, Result};
use hakurei_client::world::{
    CastRequest, EndTurnRequest, GetStateRequest, MoveRequest, SubscribeRequest, World,
    battle_service_client::BattleServiceClient,
};
use tokio_stream::StreamExt;
use tonic::Request;
use tonic::transport::Channel;

/// A connected battle client. `subject` is the owner identity used to authorize
/// mutations (matches the OIDC `sub` / `dev` subject the server expects).
#[derive(Clone)]
pub struct BattleClient {
    inner: BattleServiceClient<Channel>,
    pub subject: String,
    /// #84: which battle instance this client talks to; None = legacy
    /// shared-world path (boot actor).
    pub battle_id: Option<u64>,
}

impl BattleClient {
    /// Connect to a running server using `subject` as the authenticated
    /// subject extension. `subject` must match a dev-mode registered player
    /// or a real OIDC sub for prod auth.
    pub async fn connect(addr: &str, subject: &str) -> Result<Self> {
        let uri = if addr.starts_with("http://") || addr.starts_with("https://") {
            addr.to_string()
        } else {
            format!("http://{addr}")
        };
        let channel = Channel::from_shared(uri.clone())
            .context("invalid address")?
            .connect()
            .await
            .with_context(|| format!("no server at {uri}"))?;
        Ok(BattleClient {
            inner: BattleServiceClient::new(channel),
            subject: subject.to_string(),
            battle_id: None,
        })
    }

    /// Bind this client to a specific battle instance (#84): subsequent
    /// BattleService calls route to that battle's actor.
    pub fn set_battle(&mut self, battle_id: u64) {
        self.battle_id = Some(battle_id);
    }

    /// Subscribe to the full-world snapshot stream.
    pub async fn subscribe(
        &mut self,
    ) -> Result<impl StreamExt<Item = Result<World, tonic::Status>> + '_> {
        let stream = self
            .inner
            .subscribe(self.authed(SubscribeRequest {
                battle_id: self.battle_id,
            }))
            .await
            .context("subscribe RPC")?
            .into_inner();
        Ok(stream)
    }

    /// Build a request carrying this client's subject as an auth extension,
    /// so the server's OIDC interceptor (dev mode) honors per-client identity
    /// instead of collapsing everyone to "dev".
    fn authed<T>(&self, inner: T) -> Request<T> {
        let mut req = Request::new(inner);
        // Extensions do NOT cross the wire; the subject must travel in
        // metadata so the server's dev-mode interceptor can read it (#79 e2e).
        req.metadata_mut().insert(
            "x-hakurei-subject",
            self.subject.parse().expect("subject is valid header value"),
        );
        req.extensions_mut().insert(self.subject.clone());
        req
    }

    /// Single authoritative snapshot (also the liveness probe).
    pub async fn get_state(&mut self) -> Result<World> {
        Ok(self
            .inner
            .get_state(self.authed(GetStateRequest {
                battle_id: self.battle_id,
            }))
            .await
            .context("get_state RPC")?
            .into_inner())
    }

    /// Issue a command. Returns whether the sim accepted it.
    pub async fn apply(&mut self, cmd: Command) -> Result<bool> {
        let accepted = match cmd {
            Command::Move { actor, path } => {
                self.inner
                    .r#move(
                        self.authed(MoveRequest {
                            battle_id: self.battle_id,
                            actor,
                            path: path
                                .into_iter()
                                .map(|c| hakurei_client::world::Coord { x: c.x, y: c.y })
                                .collect(),
                        }),
                    )
                    .await
                    .context("move RPC")?
                    .into_inner()
                    .accepted
            }
            Command::ApplySpellcard {
                caster,
                card_index,
                target,
            } => {
                self.inner
                    .cast_spellcard(self.authed(CastRequest {
                        battle_id: self.battle_id,
                        caster,
                        card_index,
                        target: Some(hakurei_client::world::Coord {
                            x: target.x,
                            y: target.y,
                        }),
                    }))
                    .await
                    .context("cast RPC")?
                    .into_inner()
                    .accepted
            }
            Command::EndTurn => {
                self.inner
                    .end_turn(self.authed(EndTurnRequest {
                        battle_id: self.battle_id,
                    }))
                    .await
                    .context("end_turn RPC")?
                    .into_inner()
                    .accepted
            }
        };
        Ok(accepted)
    }

    /// Convenience: end the current turn (advance to next entity).
    pub async fn end_turn(&mut self) -> Result<bool> {
        self.apply(Command::EndTurn).await
    }
}

/// Helper: is `entity` one of `ours` (the entities this agent controls)?
pub fn is_ours(entity: crate::command::EntityId, ours: &[crate::command::EntityId]) -> bool {
    ours.contains(&entity)
}
