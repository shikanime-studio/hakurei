//! Background networking for the thin client (framework-agnostic).
//!
//! A dedicated tokio runtime (in its own OS thread) owns the gRPC connection.
//! It:
//! 1. Connects to the server and calls Subscribe() — a stream of full world
//!    snapshots (one immediately, then one per state change; ADR-0007).
//! 2. Forwards each snapshot into an unbounded channel to the UI.
//! 3. Reads outgoing commands from the UI and issues them as individual
//!    Move/CastSpellcard/EndTurn RPCs.
//!
//! The UI communicates purely via channels — no locks on the render path.
//! This module carries no UI-framework imports so the gpui port reuses it
//! unchanged (the `Resource` wrappers live in `resources.rs`).

use std::sync::Arc;
use std::thread;

use hakurei_client::world::{
    CastRequest, DeclaredCard, EndTurnRequest, EntityState, GetStateRequest, Glyph, MoveRequest,
    ResetRequest, SubscribeRequest, World, battle_service_client::BattleServiceClient,
    lobby_service_client::LobbyServiceClient,
};
use tokio::sync::mpsc;

/// #401 (UI half): the declared-deck join request. The net task performs the
/// `SelectCharacter` handshake before subscribing, which starts a private
/// battle with the player's declared kit.
#[derive(Debug, Clone)]
pub struct JoinRequest {
    pub class: u32,
    pub declared_cards: Vec<String>,
    /// #317: the authored spell-point build (deck index -> points, cap 5).
    /// Empty = the stored sheet build applies.
    pub spell_points: std::collections::HashMap<u32, u32>,
}

/// A command from the UI, already split by verb (ADR-0007: one RPC per verb
/// instead of a generic Apply envelope).
pub enum Command {
    Move {
        actor: u32,
        path: Vec<hakurei_client::world::Coord>,
    },
    Cast {
        caster: u32,
        card_index: u32,
        target: hakurei_client::world::Coord,
    },
    EndTurn,
}

/// #229: minimal progression readout for the HUD.
#[derive(Clone, Debug)]
pub(crate) struct ProgressionInfo {
    pub level: u32,
    pub xp: u64,
    /// XP required to clear the *current* level (i.e. threshold for `level+1`).
    pub xp_for_next: u64,
    /// #233: next kit-width unlock level (L3 = 2nd card, L5 = 3rd card), or 0
    /// when maxed.
    pub next_unlock_level: u32,
    /// Cumulative XP needed for `next_unlock_level`.
    pub next_unlock_xp: u64,
    /// Human label for the next unlock, e.g. "2nd spellcard".
    pub next_unlock_label: String,
}

/// net task → UI: a fresh authoritative snapshot replaces the projection.
pub enum ProjectionUpdate {
    Snapshot(ProjectionWorld),
    /// #401: the SelectCharacter join handshake succeeded. Every later request
    /// carries this battle id.
    Joined(u64),
    /// #401: the join handshake was rejected (bad declaration, subject
    /// missing, character claimed). The player stays on the world hub and
    /// may fix the deck and retry.
    JoinFailed(String),
    /// Exploration: the overworld task reports the player's current zone id.
    Location(String),
}

/// Simplified snapshot — carries full entity list.
pub struct ProjectionWorld {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub winner: Option<u32>,
    pub entities: Vec<EntityState>,
    /// Announced cards that have not gone off yet.
    pub declared: Vec<DeclaredCard>,
    /// Zones that hurt whoever starts a turn in them.
    pub glyphs: Vec<Glyph>,
    /// #229: account progression for the authenticated subject.
    pub progression: Option<ProgressionInfo>,
    /// #208: server build version from the snapshot (negotiation check).
    pub server_version: String,
}

/// Spawns the background tokio runtime + net task in a dedicated OS thread.
/// Returns immediately; the thread runs for the app's lifetime. `session`
/// seeds the shared token slot (None = dev mode); `auth_cfg` drives proactive
/// token refresh inside the net loop (issue #28); `store` persists any
/// rotated refresh token so the next launch can resume (#207 box 6).
/// `join` (#401) performs the SelectCharacter deck-declaration handshake
/// before the first Subscribe; `join_retry_rx` carries later deck choices so
/// a rejected declaration can be fixed and retried without respawning the task.
pub fn spawn_net_task(
    addr: String,
    session: Option<crate::auth::Session>,
    auth_cfg: Option<crate::auth::AuthConfig>,
    store: std::sync::Arc<dyn crate::session_store::SessionStore>,
    join: JoinRequest,
    mut join_retry_rx: mpsc::UnboundedReceiver<JoinRequest>,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    mut reset_rx: mpsc::UnboundedReceiver<()>,
    update_tx: mpsc::UnboundedSender<ProjectionUpdate>,
) {
    let token_slot: TokenSlot = Arc::new(std::sync::RwLock::new(
        session.as_ref().map(|s| s.id_token.clone()),
    ));
    thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("net: failed to start tokio runtime: {e}");
                return;
            }
        };
        rt.block_on(async move {
            let mut current = session.clone();
            // #401: once a join handshake succeeds, later reconnects (Play
            // Again, a lost connection) return to the same battle.
            let mut joined_battle_id: Option<u64> = None;
            loop {
                // Proactive refresh (#28): rotate the bearer when expiry is
                // near, before dialing.
                if let Some(new) =
                    refresh_if_due(auth_cfg.as_ref(), current.as_ref(), &token_slot).await
                {
                    // #207 box 6: the IdP may rotate the refresh token on
                    // use; persist the latest so a restart can resume.
                    crate::session_store::persist(&*store, &new);
                    current = Some(new);
                }
                if !net_main(
                    addr.clone(),
                    join.clone(),
                    &mut joined_battle_id,
                    &mut join_retry_rx,
                    &mut cmd_rx,
                    &mut reset_rx,
                    &update_tx,
                    &token_slot,
                )
                .await
                {
                    break;
                }
                // Reconnected after a reset; the loop re-runs with a fresh
                // Subscribe stream.
            }
        });
    });
}

/// Shared bearer-token slot. The interceptor reads it per request so a
/// background refresh takes effect without rebuilding clients.
pub(crate) type TokenSlot = Arc<std::sync::RwLock<Option<String>>>;

/// Rotate the shared token slot when the session is within `skew` of expiry
/// (issue #28). Returns the new session when rotated. Dev mode is a no-op.
async fn refresh_if_due(
    auth_cfg: Option<&crate::auth::AuthConfig>,
    session: Option<&crate::auth::Session>,
    slot: &TokenSlot,
) -> Option<crate::auth::Session> {
    let (cfg, sess) = match (auth_cfg, session) {
        (Some(cfg), Some(sess))
            if crate::auth::needs_refresh(sess, std::time::Duration::from_secs(60)) =>
        {
            (cfg, sess)
        }
        _ => return None,
    };
    match crate::auth::refresh(cfg, sess).await {
        Ok(new) => {
            if let Ok(mut guard) = slot.write() {
                *guard = Some(new.id_token.clone());
            }
            Some(new)
        }
        Err(e) => {
            eprintln!("net: token refresh failed (continuing with current token): {e}");
            None
        }
    }
}

/// Attach `authorization: Bearer <token>` to every outgoing request; no-op in
/// dev mode. Reads the shared slot per request so a refresh applies instantly.
pub(crate) fn auth_interceptor(
    token_slot: TokenSlot,
) -> impl FnMut(tonic::Request<()>) -> Result<tonic::Request<()>, tonic::Status> {
    move |mut req: tonic::Request<()>| {
        if let Ok(guard) = token_slot.read() {
            if let Some(token) = guard.as_ref() {
                if let Ok(value) = format!("Bearer {token}")
                    .parse::<tonic::metadata::MetadataValue<tonic::metadata::Ascii>>()
                {
                    req.metadata_mut().insert("authorization", value);
                }
            }
        }
        Ok(req)
    }
}

/// One connection lifetime. Returns true when the caller should reconnect
/// (post-reset), false on shutdown.
async fn net_main(
    addr: String,
    join: JoinRequest,
    joined_battle_id: &mut Option<u64>,
    join_retry_rx: &mut mpsc::UnboundedReceiver<JoinRequest>,
    cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
    reset_rx: &mut mpsc::UnboundedReceiver<()>,
    update_tx: &mpsc::UnboundedSender<ProjectionUpdate>,
    token_slot: &TokenSlot,
) -> bool {
    let channel = match hakurei_client::endpoint(&addr) {
        Ok(ch) => ch,
        Err(e) => {
            eprintln!("net: bad address {addr}: {e}");
            return false;
        }
    };
    let channel = match channel.connect().await {
        Ok(ch) => ch,
        Err(e) => {
            eprintln!("net: connect to {addr} failed: {e}");
            return resume(*joined_battle_id).await;
        }
    };

    // #401: the deck-declaration join handshake. A rejection (InvalidArgument
    // naming the full class kit, unauthenticated subject) goes to the world-hub
    // status line and the player may fix the deck and retry. A reconnect skips
    // the handshake and returns to the same battle.
    let battle_id = match *joined_battle_id {
        Some(id) => id,
        None => {
            let mut join_req = join;
            loop {
                let mut lobby = LobbyServiceClient::with_interceptor(
                    channel.clone(),
                    auth_interceptor(token_slot.clone()),
                );
                match lobby
                    .select_character(hakurei_client::world::SelectCharacterRequest {
                        class: join_req.class,
                        declared_cards: join_req.declared_cards.clone(),
                        spell_points: join_req.spell_points.clone(),
                        battle_id: None,
                    })
                    .await
                {
                    Ok(resp) => {
                        let id = resp.into_inner().battle_id;
                        // A friend or an agent joins with this number.
                        eprintln!("net: joined battle {id}");
                        *joined_battle_id = Some(id);
                        let _ = update_tx.send(ProjectionUpdate::Joined(id));
                        break id;
                    }
                    Err(status) => {
                        let msg = format!("join failed: {status}");
                        eprintln!("net: {msg}");
                        let _ = update_tx.send(ProjectionUpdate::JoinFailed(msg));
                        // Wait for the player to fix the deck and re-enter;
                        // a closed retry channel ends the task.
                        match join_retry_rx.recv().await {
                            Some(next) => join_req = next,
                            None => return false,
                        }
                    }
                }
            }
        }
    };

    let mut subscribe_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut stream = match subscribe_client
        .subscribe(SubscribeRequest { battle_id })
        .await
    {
        Ok(s) => s.into_inner(),
        Err(e) => {
            eprintln!("net: subscribe failed: {e}");
            return e.code() != tonic::Code::NotFound && resume(*joined_battle_id).await;
        }
    };

    // Outgoing mutation clients (ADR-0007: one RPC per verb).
    let mut move_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut cast_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut turn_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut reset_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    // Liveness probe (replaces Keepalive): a cheap unary GetState.
    let mut state_client =
        BattleServiceClient::with_interceptor(channel, auth_interceptor(token_slot.clone()));

    // Liveness ping cadence (was Keepalive; now GetState per ADR-0007).
    let mut keepalive = tokio::time::interval(std::time::Duration::from_secs(20));

    loop {
        tokio::select! {
            // Incoming server → UI: full snapshots only.
            msg = stream.message() => {
                match msg {
                    Ok(Some(world)) => {
                        handle_snapshot(world, update_tx);
                    }
                    Ok(None) => {
                        eprintln!("net: subscribe stream closed by server");
                        return resume(*joined_battle_id).await;
                    }
                    Err(e) => {
                        eprintln!("net: subscribe stream error: {e}");
                        return resume(*joined_battle_id).await;
                    }
                }
            }
            // Outgoing UI → server: verb RPCs.
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(Command::Move { actor, path }) => {
                        if let Err(e) = move_client.r#move(MoveRequest { battle_id,
                            actor,
                            path,
                        }).await {
                            eprintln!("net: move failed: {e}");
                        }
                    }
                    Some(Command::Cast { caster, card_index, target }) => {
                        if let Err(e) = cast_client.cast_spellcard(CastRequest { battle_id,
                            caster,
                            card_index,
                            target: Some(target),
                        }).await {
                            eprintln!("net: cast failed: {e}");
                        }
                    }
                    Some(Command::EndTurn) => {
                        if let Err(e) = turn_client.end_turn(EndTurnRequest { battle_id }).await {
                            eprintln!("net: end_turn failed: {e}");
                        }
                    }
                    None => {
                        eprintln!("net: command channel closed, shutting down");
                        return false;
                    }
                }
            }
            // Outgoing UI → server: battle reset.
            reset = reset_rx.recv() => {
                match reset {
                    Some(()) => {
                        if let Err(e) = reset_client.reset(ResetRequest { battle_id }).await {
                            eprintln!("net: reset failed: {e}");
                        }
                        return true; // reconnect for a fresh Subscribe stream
                    }
                    None => {
                        eprintln!("net: reset channel closed, shutting down");
                        return false;
                    }
                }
            }
            // Liveness: cheap unary GetState keeps intermediaries happy and
            // detects a dead connection even when no snapshots are flowing.
            _ = keepalive.tick() => {
                if let Err(e) = state_client.get_state(GetStateRequest { battle_id }).await {
                    eprintln!("net: liveness get_state failed: {e}");
                    return true; // reconnect
                }
            }
        }
    }
}

/// Whether to reconnect after losing the server. The server saves every battle,
/// so a joined one is still there once a server answers again.
async fn resume(joined_battle_id: Option<u64>) -> bool {
    if joined_battle_id.is_some() {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    joined_battle_id.is_some()
}

fn handle_snapshot(world: World, update_tx: &mpsc::UnboundedSender<ProjectionUpdate>) {
    let _ = update_tx.send(ProjectionUpdate::Snapshot(ProjectionWorld {
        tick: world.tick,
        active_entity: world.active_entity,
        width: world.width,
        height: world.height,
        winner: world.winner,
        entities: world.entities,
        declared: world.declared,
        glyphs: world.glyphs,
        server_version: world.server_version,
        progression: world.progress.as_ref().map(|p| ProgressionInfo {
            level: p.level,
            xp: p.xp,
            xp_for_next: p.xp_for_next,
            next_unlock_level: p.next_unlock_level,
            next_unlock_xp: p.next_unlock_xp,
            next_unlock_label: p.next_unlock_label.clone(),
        }),
    }));
}

/// Spawns a lightweight overworld task (zone location + travel) on its own
/// tokio runtime thread. Started once the session is known (character select);
/// reports the current zone via `update_tx` and executes Travel requests from
/// `travel_rx`. Exploration only — the battle net task is unaffected.
pub fn spawn_overworld_task(
    addr: String,
    session: Option<crate::auth::Session>,
    update_tx: mpsc::UnboundedSender<ProjectionUpdate>,
    mut travel_rx: mpsc::UnboundedReceiver<String>,
) {
    let token_slot: TokenSlot = std::sync::Arc::new(std::sync::RwLock::new(
        session.as_ref().map(|s| s.id_token.clone()),
    ));
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("overworld runtime");
        rt.block_on(async move {
            use hakurei_client::world::overworld_service_client::OverworldServiceClient;
            use hakurei_client::world::{GetLocationRequest, TravelRequest};
            let channel = match hakurei_client::endpoint(&addr) {
                Ok(c) => match c.connect().await {
                    Ok(conn) => conn,
                    Err(e) => {
                        eprintln!("overworld: connect failed: {e}");
                        return;
                    }
                },
                Err(e) => {
                    eprintln!("overworld: bad addr: {e}");
                    return;
                }
            };
            let mut client =
                OverworldServiceClient::with_interceptor(channel, auth_interceptor(token_slot));
            // Report the starting zone.
            match client.get_location(GetLocationRequest {}).await {
                Ok(resp) => {
                    let _ = update_tx.send(ProjectionUpdate::Location(resp.into_inner().zone_id));
                }
                Err(e) => eprintln!("overworld: get_location failed: {e}"),
            }
            while let Some(target) = travel_rx.recv().await {
                match client
                    .travel(TravelRequest {
                        target_zone: target,
                    })
                    .await
                {
                    Ok(resp) => {
                        let _ =
                            update_tx.send(ProjectionUpdate::Location(resp.into_inner().zone_id));
                    }
                    Err(e) => eprintln!("overworld: travel failed: {e}"),
                }
            }
        });
    });
}
