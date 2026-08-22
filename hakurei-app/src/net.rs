//! Background networking for the Bevy thin-client.
//!
//! A dedicated tokio runtime (in its own OS thread) owns the gRPC connection.
//! It:
//! 1. Connects to the server.
//! 2. Calls Watch() — receives a snapshot then live events, feeding them into
//!    an unbounded channel to Bevy.
//! 3. Reads outgoing commands from Bevy and calls Apply().
//! 4. Periodically calls Keepalive for liveness.
//!
//! Bevy communicates purely via channels — no locks on the render path.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::thread;

use bevy::prelude::Resource;
use hakurei_server::world::watch_response::Body;
use hakurei_server::world::world_service_client::WorldServiceClient;
use hakurei_server::world::{
    ApplyRequest, Command, EntityState, Event, ResetRequest, WatchRequest, WatchResponse,
};
use tokio::sync::mpsc;

/// Bevy → net task: outgoing commands to apply.
#[derive(Resource)]
pub struct NetCommands(pub mpsc::UnboundedSender<Command>);

/// Bevy → net task: request a battle reset ("Play Again").
#[derive(Resource)]
pub struct ResetCommands(pub mpsc::UnboundedSender<()>);

/// The read-only world projection held by Bevy, rebuilt from Watch deltas.
#[derive(Resource)]
pub struct WorldProjection {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub winner: Option<u32>,
    pub entities: HashMap<u32, EntityState>,
    pub frozen_entities: HashSet<u32>,
    pub flash_rejected: bool,
}

impl Default for WorldProjection {
    fn default() -> Self {
        Self {
            tick: 0,
            active_entity: 0,
            width: 0,
            height: 0,
            winner: None,
            entities: HashMap::new(),
            frozen_entities: HashSet::new(),
            flash_rejected: false,
        }
    }
}

/// net task → Bevy: snapshot updates + live event deltas.
pub enum ProjectionUpdate {
    Snapshot(ProjectionWorld),
    Event(Event),
}

/// Simplified snapshot — carries full entity list.
pub struct ProjectionWorld {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub winner: Option<u32>,
    pub entities: Vec<EntityState>,
}

/// Spawns the background tokio runtime + net task in a dedicated OS thread.
/// Returns immediately; the thread runs for the app's lifetime. After a reset
/// the connection is re-established so the client receives a fresh snapshot.
/// `session` seeds the shared token slot (None = dev mode); `auth_cfg` drives
/// proactive token refresh inside the net loop (issue #28).
pub fn spawn_net_task(
    addr: String,
    session: Option<crate::auth::Session>,
    auth_cfg: Option<crate::auth::AuthConfig>,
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
            loop {
                // Proactive refresh (issue #28): rotate the bearer when expiry
                // is near, before dialing. Keep the rotated session so the
                // next refresh uses its (rotated) refresh_token.
                if let Some(new) =
                    refresh_if_due(auth_cfg.as_ref(), current.as_ref(), &token_slot).await
                {
                    current = Some(new);
                }
                if !net_main(
                    addr.clone(),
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
                // Watch stream (and a refreshed token, if due).
            }
        });
    });
}

/// Shared bearer-token slot. The interceptor reads it per request so a
/// background refresh takes effect without rebuilding clients.
type TokenSlot = std::sync::Arc<std::sync::RwLock<Option<String>>>;

/// Rotate the shared token slot when the session is within `skew` of expiry
/// (issue #28). Returns the new session when rotated (caller keeps it so the
/// next refresh uses the rotated refresh_token). Dev mode (no config/session)
/// is a no-op. A failed refresh keeps the current token: the server rejects
/// it and the user re-logs in, which beats dropping a working connection on a
/// transient IdP error.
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

/// Attach `authorization: Bearer <token>` to every outgoing request; no-op
/// when the client runs in dev mode (no session token). Reads the shared slot
/// per request so a background refresh takes effect immediately (issue #28).
fn auth_interceptor(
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
/// (post-reset), false on shutdown. Token freshness is managed by the caller
/// (refresh before each cycle); this function only consumes the slot.
async fn net_main(
    addr: String,
    cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
    reset_rx: &mut mpsc::UnboundedReceiver<()>,
    update_tx: &mpsc::UnboundedSender<ProjectionUpdate>,
    token_slot: &TokenSlot,
) -> bool {
    let channel = match tonic::transport::Channel::from_shared(addr.clone()) {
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
            return false;
        }
    };
    // Interceptor closures are not Clone, so each client gets its own from
    // the (cheaply clonable) channel.
    let mut watch_client = WorldServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut stream = match watch_client.watch(WatchRequest {}).await {
        Ok(s) => s.into_inner(),
        Err(e) => {
            eprintln!("net: watch failed: {e}");
            return false;
        }
    };

    // Outgoing Apply commands + reset.
    let mut apply_client = WorldServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut reset_client = WorldServiceClient::with_interceptor(
        channel,
        auth_interceptor(token_slot.clone()),
    );

    // Issue #17: detect dropped frames. Every broadcast event carries the
    // authoritative world `tick`; if we observe a gap larger than one, the
    // stream lost frames and the local projection is stale. We drop the stream
    // and reconnect (returning true) so a fresh Watch() re-syncs the snapshot.
    let mut last_event_tick: u64 = 0;

    loop {
        tokio::select! {
            // Incoming server → Bevy.
            msg = stream.message() => {
                match msg {
                    Ok(Some(resp)) => {
                        // Inspect the event tick before forwarding, so a gap can
                        // trigger a resync without corrupting the projection.
                        if let Some(Body::Event(ev)) = &resp.body {
                            let t = ev.tick;
                            if last_event_tick != 0 && t > last_event_tick + 1 {
                                eprintln!(
                                    "net: event tick gap detected (last={last_event_tick}, got={t}); resyncing"
                                );
                                return true; // reconnect → fresh Watch snapshot
                            }
                            last_event_tick = t;
                        }
                        handle_watch_response(resp, update_tx);
                    }
                    Ok(None) => {
                        eprintln!("net: watch stream closed by server");
                        return false;
                    }
                    Err(e) => {
                        eprintln!("net: watch stream error: {e}");
                        return false;
                    }
                }
            }
            // Outgoing Bevy → server.
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(command) => {
                        let req = ApplyRequest { command: Some(command) };
                        if let Err(e) = apply_client.apply(req).await {
                            eprintln!("net: apply failed: {e}");
                        }
                    }
                    None => {
                        eprintln!("net: command channel closed, shutting down");
                        return false;
                    }
                }
            }
            // Outgoing Bevy → server: battle reset.
            reset = reset_rx.recv() => {
                match reset {
                    Some(()) => {
                        if let Err(e) = reset_client.reset(ResetRequest {}).await {
                            eprintln!("net: reset failed: {e}");
                        }
                        return true; // reconnect for a fresh snapshot
                    }
                    None => {
                        eprintln!("net: reset channel closed, shutting down");
                        return false;
                    }
                }
            }
        }
    }
}

fn handle_watch_response(resp: WatchResponse, update_tx: &mpsc::UnboundedSender<ProjectionUpdate>) {
    use hakurei_server::world::watch_response::Body;
    match resp.body {
        Some(Body::Snapshot(world)) => {
            let _ = update_tx.send(ProjectionUpdate::Snapshot(ProjectionWorld {
                tick: world.tick,
                active_entity: world.active_entity,
                width: world.width,
                height: world.height,
                winner: world.winner,
                entities: world.entities,
            }));
        }
        Some(Body::Event(event)) => {
            let _ = update_tx.send(ProjectionUpdate::Event(event));
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{handle_watch_response, ProjectionUpdate, WatchResponse};
    use hakurei_server::world::{watch_response::Body, World};
    use tokio::sync::mpsc;

    /// Drive a single snapshot `WatchResponse` through the real client mapping
    /// and return the resulting projection winner. Regression test for #11:
    /// a Hakurei (faction 0) win must not collapse to `None` via the old
    /// `winner != 0` sentinel.
    fn winner_of_snapshot(winner: Option<u32>) -> Option<u32> {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let resp = WatchResponse {
            body: Some(Body::Snapshot(World {
                winner,
                ..Default::default()
            })),
        };
        handle_watch_response(resp, &tx);
        match rx.try_recv() {
            Ok(ProjectionUpdate::Snapshot(w)) => w.winner,
            _ => panic!("expected snapshot update"),
        }
    }

    #[test]
    fn hakurei_win_is_not_collapsed_to_none() {
        // Regression for #11: a Hakurei (faction 0) victory must survive the
        // client mapping as Some(0). The old `(winner != 0).then_some(..)`
        // code collapsed it to None, making a Hakurei win invisible.
        assert_eq!(winner_of_snapshot(Some(0)), Some(0));
        assert_eq!(winner_of_snapshot(None), None);
        assert_eq!(winner_of_snapshot(Some(2)), Some(2));
    }
}
