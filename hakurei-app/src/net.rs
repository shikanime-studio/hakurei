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
use std::thread;

use bevy::prelude::Resource;
use hakurei_server::world::world_service_client::WorldServiceClient;
use hakurei_server::world::{
    ApplyRequest, Command, EntityState, Event, WatchRequest, WatchResponse,
};
use tokio::sync::mpsc;
use tonic::transport::Channel;

/// Bevy → net task: outgoing commands to apply.
#[derive(Resource)]
pub struct NetCommands(pub mpsc::UnboundedSender<Command>);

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
/// Returns immediately; the thread runs for the app's lifetime.
pub fn spawn_net_task(
    addr: String,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    update_tx: mpsc::UnboundedSender<ProjectionUpdate>,
) {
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
        rt.block_on(net_main(addr, &mut cmd_rx, &update_tx));
    });
}

async fn net_main(
    addr: String,
    cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
    update_tx: &mpsc::UnboundedSender<ProjectionUpdate>,
) {
    let client = match WorldServiceClient::<Channel>::connect(addr.clone()).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("net: connect to {addr} failed: {e}");
            return;
        }
    };

    // Start Watch stream.
    let mut watch_client = client.clone();
    let mut stream = match watch_client.watch(WatchRequest {}).await {
        Ok(s) => s.into_inner(),
        Err(e) => {
            eprintln!("net: watch failed: {e}");
            return;
        }
    };

    // Outgoing Apply commands.
    let mut apply_client = client.clone();

    loop {
        tokio::select! {
            // Incoming server → Bevy.
            msg = stream.message() => {
                match msg {
                    Ok(Some(resp)) => {
                        handle_watch_response(resp, update_tx);
                    }
                    Ok(None) => {
                        eprintln!("net: watch stream closed by server");
                        break;
                    }
                    Err(e) => {
                        eprintln!("net: watch stream error: {e}");
                        break;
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
                        break;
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
                winner: (world.winner != 0).then_some(world.winner),
                entities: world.entities,
            }));
        }
        Some(Body::Event(event)) => {
            let _ = update_tx.send(ProjectionUpdate::Event(event));
        }
        None => {}
    }
}
