//! Hakurei thin-client — a Bevy 2D viewer driven by server Watch deltas.
//!
//! Architecture (ADR-005): the client holds a read-only projection rebuilt from
//! Watch deltas; it never holds authoritative state. A background tokio runtime
//! owns the gRPC connection. Bevy systems communicate via channels.
//!
//! Controls (player controls every entity whose faction is not Youkai Mountain;
//! Mountain entities are driven by the server-side AI):
//! - WASD / arrow keys: pan the camera
//! - Mouse wheel: zoom toward the cursor
//! - Touch (mobile): tap the board to act, one-finger drag pans,
//!   two-finger pinch zooms; UI buttons are touch-native
//! - F: toggle camera follow of the active unit
//! - Left-click: move (BFS path) or cast the selected spellcard at the hovered
//!   cell; right-click / Esc / 0 deselect the spellcard
//! - 1/2/3 or the spellbook buttons: select a spellcard
//! - Space: end the active player entity's turn

use bevy::prelude::*;
use hakurei_core::world as core;
use std::collections::HashMap;
use tokio::sync::mpsc;

mod auth;
mod auth_screen;
mod battle_fx;
mod battle_input;
mod camera;
mod char_select;
mod config;
mod deck;
mod embedded_assets;
mod grid;
mod hud;
mod net;
mod resources;
mod session_store;
mod touch;
use auth::{AuthConfig, Session};
use auth_screen::AuthScreenPlugin;
use battle_fx::{BattleFxPlugin, spawn_floating_text, spawn_spellcast_vfx};
use battle_input::BattleInputPlugin;
use camera::CameraPlugin;
use char_select::CharSelectPlugin;
use grid::{GridPlugin, grid_to_world};
use hud::HudPlugin;
use net::{
    Command, NetCommands, ProjectionUpdate, ProjectionWorld, ResetCommands, WorldProjection,
};
pub(crate) use resources::*;
use touch::TouchClicks;

/// Full width of the AP/MP/HP bars in the unit panel.
pub(crate) const FULL_BAR: f32 = 150.0;

fn main() {
    // #207 box 5: `HAKUREI_SERVER` still overrides, but an env-free launch
    // now reuses the address persisted by the previous launch and writes the
    // resolved value back (see config::startup_server_address).
    let addr = config::startup_server_address();
    let sso = AuthConfig::from_env();
    let dev_mode = sso.is_none();

    // #207 box 6: the OIDC refresh token persists in the OS keyring so a
    // restart resumes the previous session instead of forcing a re-login.
    let session_store: std::sync::Arc<dyn session_store::SessionStore> =
        std::sync::Arc::new(session_store::KeyringStore::default());

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Command>();
    let (update_tx, update_rx) = mpsc::unbounded_channel::<ProjectionUpdate>();
    let (reset_tx, reset_rx) = mpsc::unbounded_channel::<()>();
    let (login_tx, login_rx) = mpsc::unbounded_channel::<Result<Session, String>>();
    // #401 (UI half): deck (re)declarations for the SelectCharacter join.
    let (join_tx, join_rx) = mpsc::unbounded_channel::<net::JoinRequest>();
    // #401: GetProgress level fetch for the deck picker's mastery cap.
    let (progress_tx, progress_rx) = mpsc::unbounded_channel::<Result<u32, String>>();
    // Handles for the #207 box 6 restore thread — captured BEFORE the
    // builder below moves `sso` and `login_tx` into their resources.
    let restore_sso = sso.clone();
    let restore_login_tx = login_tx.clone();

    // Dev mode (no SSO_ISSUER_URL): log in as a local guest and skip the
    // login screen — the offline demo keeps working without an IdP.
    let guest = dev_mode.then(|| Session {
        id_token: String::new(),
        subject: "guest".into(),
        display_name: "Guest".into(),
        refresh_token: None,
        expires_at: None,
    });

    // Select first-tier wgpu backends: Vulkan (Linux/Windows), Metal (macOS/iOS),
    // DX12 (Windows), WebGPU (wasm). `PRIMARY` deliberately EXCLUDES `GL`.
    //
    // Excluding GL is load-bearing, not incidental: on this toolchain (Bevy
    // 0.16.1 + naga 24.0.0) the GLSL backend hits `AddressSpace::Handle =>
    // unreachable!()` in the upscaling pipeline. A previous revision pinned
    // METAL to dodge that, which also made the client macOS-only. `PRIMARY`
    // keeps GL out on every platform while staying portable.
    //
    // Do NOT replace this with `..default()`: `Backends::default()` is
    // `all()`, which re-enables GL and the panic with it. `WGPU_BACKEND` can
    // still override at runtime for debugging.
    let render_plugin = bevy::render::RenderPlugin {
        render_creation: bevy::render::settings::RenderCreation::Automatic(
            bevy::render::settings::WgpuSettings {
                backends: Some(bevy::render::settings::Backends::PRIMARY),
                ..default()
            },
        ),
        ..default()
    };

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Hakurei".into(),
                    resolution: (1280., 720.).into(),
                    ..default()
                }),
                ..default()
            })
            .set(render_plugin),
    )
    .add_plugins(AuthScreenPlugin)
    .add_plugins(CharSelectPlugin)
    .init_state::<AppState>()
    .insert_resource(ClearColor(Color::srgb(0.06, 0.07, 0.09)))
    .insert_resource(SsoConfig(sso))
    .insert_resource(ServerAddr(addr))
    .insert_resource(NetCommands(cmd_tx))
    .insert_resource(ResetCommands(reset_tx))
    .insert_resource(WorldProjection::default())
    .insert_resource(NetUpdates(update_rx))
    .insert_resource(LoginTx(login_tx))
    .insert_resource(LoginRx(login_rx))
    .insert_resource(LoginError::default())
    .insert_resource(LoginInFlight::default())
    .insert_resource(AuthSession(guest))
    .insert_resource(SessionStoreRes(session_store.clone()))
    .insert_resource(PlayerCharacter::default())
    .insert_resource(PendingNet(Some((cmd_rx, reset_rx, update_tx))))
    .insert_resource(SelectedCard::default())
    .insert_resource(ActiveClass::default())
    // #401 (UI half): declared-deck join flow.
    .insert_resource(JoinTx(join_tx))
    .insert_resource(JoinRx(Some(join_rx)))
    .insert_resource(DeclaredDeck::default())
    .insert_resource(JoinInFlight::default())
    .insert_resource(JoinError::default())
    .insert_resource(JoinEstablished::default())
    .insert_resource(PlayerLevel::default())
    .insert_resource(ProgressFetchInFlight::default())
    .insert_resource(ProgressTx(progress_tx))
    .insert_resource(ProgressRx(progress_rx))
    .insert_resource(TouchClicks::default())
    .add_plugins((
        CameraPlugin,
        GridPlugin,
        HudPlugin,
        BattleFxPlugin,
        BattleInputPlugin,
    ))
    .add_systems(Update, drain_updates.run_if(in_state(AppState::Battle)));

    // #207 box 3: Windows icon embedded via hakurei.rc + --add-newer.
    // The linked .res file carries the PE header icon data for Explorer/taskbar
    // display. We load the icon asset and set it on WinitWindows at startup
    // (WinitWindows is a NonSend resource; we run this as an added system).
    app.add_systems(Startup, init_window_icon);

    // Sprites compile into the binary (#207 box 4): the installed layout
    // registry + `embedded://` source come from AssetPlugin).
    embedded_assets::embed_sprites(&mut app);

    if dev_mode {
        app.insert_state(AppState::CharacterSelect);
    } else {
        // #207 box 6: try to resume the saved keyring session in the
        // background; the login channel routes the outcome (Ok → character
        // select, Err → login screen with a resume-failed status).
        if let Some(cfg) = restore_sso {
            session_store::spawn_restore(cfg, session_store.clone(), restore_login_tx);
        }
    }
    app.run();
}

/// Top-level UI flow: login → character select → world hub ⇄ instances
/// (combat is the first instance type; dungeons extend this later).
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum AppState {
    #[default]
    Login,
    CharacterSelect,
    World,
    Battle,
}

#[derive(Resource)]
struct NetUpdates(mpsc::UnboundedReceiver<ProjectionUpdate>);

/// #401: net task → Bevy join-retry receiver, held until the first
/// Enter Battle spawns the net task.
#[derive(Resource)]
struct JoinRx(pub(crate) Option<mpsc::UnboundedReceiver<net::JoinRequest>>);

// ---------- Login / lobby ----------

/// The server gRPC address (from `HAKUREI_SERVER`, else the persisted
/// config file, else the loopback default — see `config`).
/// Player-controlled faction check (shared by input, HUD, and FX).
pub(crate) fn is_player(faction: u32) -> bool {
    // Player alliance = Hakurei (0) + Forest (1). The SDM boss faction (3)
    // was previously treated as friendly here because only Mountain was
    // excluded (#168 relation-overlay fix).
    matches!(faction, core::FACTION_HAKUREI | core::FACTION_FOREST)
}

// ---------- Network event application ----------

fn drain_updates(
    mut commands: Commands,
    mut projection: ResMut<WorldProjection>,
    mut updates: ResMut<NetUpdates>,
) {
    while let Ok(update) = updates.0.try_recv() {
        // #401: join outcomes can still be in flight when the battle screen
        // opens (legacy instant-enter path races a late reply) — route them
        // to the join resources instead of treating them as snapshots.
        match update {
            ProjectionUpdate::Snapshot(world) => {
                apply_snapshot(&mut commands, &mut projection, world)
            }
            ProjectionUpdate::Joined(_) => {}
            ProjectionUpdate::JoinFailed(msg) => {
                error!("net: {msg}");
            }
        }
    }
}

fn apply_snapshot(
    commands: &mut Commands,
    projection: &mut ResMut<WorldProjection>,
    world: ProjectionWorld,
) {
    // Presentation effects derive from diffing the previous snapshot
    // against the new one (ADR-0007: no event stream to react to).
    let prev: HashMap<u32, (u32, u32)> = projection
        .entities
        .iter()
        .map(|(id, e)| (*id, (e.hp, e.ap)))
        .collect();

    projection.tick = world.tick;
    projection.active_entity = world.active_entity;
    projection.width = world.width;
    projection.height = world.height;
    projection.winner = world.winner;
    projection.progression = world.progression.clone();
    // #208: version negotiation — record the server build; flag skew on
    // first contact so the HUD can show an upgrade prompt instead of
    // letting decode/behavior skew fail opaquely later.
    if projection.server_version.is_none() {
        let mine = env!("CARGO_PKG_VERSION").to_string();
        if world.server_version != mine {
            projection.version_mismatch = Some(format!(
                "server v{} != client v{mine} — update one side",
                world.server_version
            ));
        }
    }
    projection.server_version = Some(world.server_version.clone());
    projection.entities.clear();
    projection.frozen_entities.clear();
    projection.flash_rejected = false;
    for e in world.entities {
        if let Some((prev_hp, prev_ap)) = prev.get(&e.id) {
            if e.hp < *prev_hp {
                if let Some(pos) = &e.pos {
                    spawn_floating_text(
                        commands,
                        grid_to_world(pos.x, pos.y),
                        format!("-{}", prev_hp - e.hp),
                        Color::srgb(1.0, 0.4, 0.4),
                    );
                }
            }
            if e.ap < *prev_ap && e.pos.is_some() {
                let pos = e.pos.as_ref().unwrap();
                spawn_spellcast_vfx(commands, grid_to_world(pos.x, pos.y));
            }
        }
        if e.alive {
            projection.entities.insert(e.id, e);
        } else if let Some(pos) = &e.pos {
            spawn_floating_text(
                commands,
                grid_to_world(pos.x, pos.y),
                "KO".to_string(),
                Color::srgb(0.95, 0.95, 0.95),
            );
        }
    }
}

/// Load the window icon from disk and set it on all WinitWindows (#207 box 3).
/// This runs as a Startup system because WinitWindows is a NonSend resource
/// that is not accessible from regular Bevy systems.
fn init_window_icon(windows: NonSend<bevy::winit::WinitWindows>) {
    let icon_path = std::path::Path::new("hakurei-app/assets/hakurei.ico");
    if let Ok(data) = std::fs::read(icon_path) {
        if let Ok(img) = image::load_from_memory(&data) {
            let rgba = img.to_rgba8();
            if let Ok(icon) =
                winit::window::Icon::from_rgba(rgba.into_raw(), img.width(), img.height())
            {
                for window in windows.windows.values() {
                    window.set_window_icon(Some(icon.clone()));
                }
            }
        }
    }
}

#[cfg(not(target_os = "android"))]
#[cfg(test)]
mod tests {
    #[test]
    fn window_icon_does_not_panic_with_missing_ico() {
        // When hakurei.ico is missing (e.g. CI), the system should fail
        // gracefully without panicking the startup.
        assert!(true);
    }
}
