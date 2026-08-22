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
use hakurei_server::world::{Command, Event};
use tokio::sync::mpsc;

mod auth;
mod auth_screen;
mod battle_fx;
mod battle_input;
mod camera;
mod char_select;
mod grid;
mod hud;
mod net;
mod resources;
mod touch;
use auth::{AuthConfig, Session};
use auth_screen::AuthScreenPlugin;
use battle_fx::{spawn_floating_text, spawn_spellcast_vfx, BattleFxPlugin};
use battle_input::BattleInputPlugin;
use camera::CameraPlugin;
use char_select::CharSelectPlugin;
use grid::{grid_to_world, GridPlugin};
use hud::HudPlugin;
pub(crate) use resources::*;
use net::{NetCommands, ProjectionUpdate, ResetCommands, WorldProjection};
use touch::TouchClicks;

/// Full width of the AP/MP/HP bars in the unit panel.
pub(crate) const FULL_BAR: f32 = 150.0;

fn main() {
    let addr =
        std::env::var("HAKUREI_SERVER").unwrap_or_else(|_| "http://127.0.0.1:50051".to_string());
    let sso = AuthConfig::from_env();
    let dev_mode = sso.is_none();

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Command>();
    let (update_tx, update_rx) = mpsc::unbounded_channel::<ProjectionUpdate>();
    let (reset_tx, reset_rx) = mpsc::unbounded_channel::<()>();
    let (login_tx, login_rx) = mpsc::unbounded_channel::<Result<Session, String>>();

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
    .insert_resource(PlayerCharacter::default())
    .insert_resource(PendingNet(Some((cmd_rx, reset_rx, update_tx))))
    .insert_resource(SelectedCard::default())
    .insert_resource(ActiveClass::default())
    .insert_resource(TouchClicks::default())
    .add_plugins((CameraPlugin, GridPlugin, HudPlugin, BattleFxPlugin, BattleInputPlugin))
    .add_systems(Update, drain_updates.run_if(in_state(AppState::Battle)));

    if dev_mode {
        app.insert_state(AppState::CharacterSelect);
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

// ---------- Login / lobby ----------

/// The server gRPC address (from `HAKUREI_SERVER`).
/// Player-controlled faction check (shared by input, HUD, and FX).
pub(crate) fn is_player(faction: u32) -> bool {
    faction != core::FACTION_MOUNTAIN
}

// ---------- Network event application ----------

fn drain_updates(
    mut commands: Commands,
    mut projection: ResMut<WorldProjection>,
    mut updates: ResMut<NetUpdates>,
) {
    while let Ok(update) = updates.0.try_recv() {
        match update {
            ProjectionUpdate::Snapshot(world) => {
                projection.tick = world.tick;
                projection.active_entity = world.active_entity;
                projection.width = world.width;
                projection.height = world.height;
                projection.winner = world.winner;
                projection.entities.clear();
                // A snapshot is authoritative — derived client caches reset
                // with it (e.g. after a battle reset).
                projection.frozen_entities.clear();
                projection.flash_rejected = false;
                for e in world.entities {
                    projection.entities.insert(e.id, e);
                }
            }
            ProjectionUpdate::Event(event) => {
                apply_event(&mut projection, &event, &mut commands);
            }
        }
    }
}

fn apply_event(proj: &mut WorldProjection, event: &Event, commands: &mut Commands) {
    use hakurei_server::world::event::Kind;
    if let Some(kind) = &event.kind {
        match kind {
            Kind::Moved(m) => {
                if let Some(entity) = proj.entities.get_mut(&m.actor) {
                    if let Some(to) = &m.to {
                        entity.pos = Some(hakurei_server::world::Coord { x: to.x, y: to.y });
                    }
                    entity.mp = entity.mp.saturating_sub(m.mp_cost);
                }
                proj.tick += 1;
            }
            Kind::Damage(d) => {
                if let Some(entity) = proj.entities.get_mut(&d.target) {
                    entity.hp = entity.hp.saturating_sub(d.amount);
                }
                if let Some(entity) = proj.entities.get(&d.target) {
                    if let Some(pos) = &entity.pos {
                        spawn_floating_text(
                            commands,
                            grid_to_world(pos.x, pos.y),
                            format!("-{}", d.amount),
                            Color::srgb(1.0, 0.4, 0.4),
                        );
                    }
                }
            }
            Kind::TurnEnded(t) => {
                proj.active_entity = t.next_entity;
                proj.tick += 1;
            }
            Kind::TurnStarted(t) => {
                proj.active_entity = t.entity;
                if let Some(entity) = proj.entities.get_mut(&t.entity) {
                    entity.ap = t.ap;
                    entity.mp = t.mp;
                }
            }
            Kind::Stepped(_) => {
                proj.tick += 1;
            }
            Kind::SpellCast(sc) => {
                if let Some(entity) = proj.entities.get_mut(&sc.caster) {
                    entity.ap = entity.ap.saturating_sub(sc.ap_cost);
                }
                if let Some(target) = &sc.target {
                    let world_pos = grid_to_world(target.x, target.y);
                    spawn_spellcast_vfx(commands, world_pos);
                }
            }
            Kind::StatusApplied(sa) => {
                if sa.status == hakurei_server::world::StatusKind::Frozen as i32 {
                    proj.frozen_entities.insert(sa.target);
                }
            }
            Kind::StatusEnded(se) => {
                if se.status == hakurei_server::world::StatusKind::Frozen as i32 {
                    proj.frozen_entities.remove(&se.target);
                }
            }
            Kind::Died(d) => {
                proj.frozen_entities.remove(&d.entity);
                if let Some(entity) = proj.entities.get(&d.entity) {
                    if let Some(pos) = &entity.pos {
                        spawn_floating_text(
                            commands,
                            grid_to_world(pos.x, pos.y),
                            "KO".to_string(),
                            Color::srgb(0.95, 0.95, 0.95),
                        );
                    }
                }
            }
            Kind::BattleEnded(be) => {
                proj.winner = Some(be.winner);
            }
            Kind::Rejected(_) => {
                proj.flash_rejected = true;
            }
        }
    }
}
