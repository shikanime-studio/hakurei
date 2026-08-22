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

use bevy::input::mouse::MouseWheel;
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::time::{Time, Timer, TimerMode};
use bevy::ui::RelativeCursorPosition;
use hakurei_core::world as core;
use hakurei_server::world::{ApplySpellcard, Command, EndTurn, Event, Move};
use tokio::sync::mpsc;

mod auth;
mod auth_screen;
mod char_select;
mod net;
mod touch;
use auth::{AuthConfig, Session};
use auth_screen::AuthScreenPlugin;
use char_select::CharSelectPlugin;
use net::{NetCommands, ProjectionUpdate, ResetCommands, WorldProjection};
use touch::TouchClicks;

const TILE_W: f32 = 64.0;
const TILE_H: f32 = 32.0;
const GRID_W: usize = 10;
const GRID_H: usize = 10;
/// Full width of the AP/MP/HP bars in the unit panel.
const FULL_BAR: f32 = 150.0;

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
    .add_systems(Startup, setup_camera)
    .add_systems(Startup, setup_grid)
    .add_systems(Startup, setup_ui)
    .add_systems(Update, drain_updates.run_if(in_state(AppState::Battle)))
    .add_systems(Update, handle_keyboard.run_if(in_state(AppState::Battle)))
    .add_systems(Update, camera_input.run_if(in_state(AppState::Battle)))
    .add_systems(Update, camera_system.run_if(in_state(AppState::Battle)))
    .add_systems(
        Update,
        touch::touch_input
            .run_if(in_state(AppState::Battle))
            .before(mouse_and_highlights),
    )
    .add_systems(
        Update,
        mouse_and_highlights.run_if(in_state(AppState::Battle)),
    )
    .add_systems(Update, sync_entities.run_if(in_state(AppState::Battle)))
    .add_systems(Update, update_reticle.run_if(in_state(AppState::Battle)))
    .add_systems(Update, update_ui.run_if(in_state(AppState::Battle)))
    .add_systems(Update, ui_buttons.run_if(in_state(AppState::Battle)))
    .add_systems(Update, advance_vfx.run_if(in_state(AppState::Battle)))
    .add_systems(Update, advance_floaters.run_if(in_state(AppState::Battle)));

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
#[derive(Resource)]
struct ServerAddr(String);

/// SSO config; `None` = dev mode (local guest).
#[derive(Resource)]
struct SsoConfig(Option<AuthConfig>);

/// Authenticated session; `None` until login completes.
#[derive(Resource, Default)]
struct AuthSession(Option<Session>);

/// The player's chosen character class (set on the character select screen).
#[derive(Resource, Default)]
struct PlayerCharacter(Option<u32>);

/// Net task receivers held until the player presses "Enter Battle".
#[derive(Resource, Default)]
struct PendingNet(
    Option<(
        mpsc::UnboundedReceiver<Command>,
        mpsc::UnboundedReceiver<()>,
        mpsc::UnboundedSender<ProjectionUpdate>,
    )>,
);

/// Login result channel (background login thread → Bevy).
#[derive(Resource)]
struct LoginRx(mpsc::UnboundedReceiver<Result<Session, String>>);

#[derive(Resource, Clone)]
struct LoginTx(mpsc::UnboundedSender<Result<Session, String>>);

/// Last login error to show on the login screen.
#[derive(Resource, Default)]
struct LoginError(Option<String>);

/// Guards against double-submitting the login flow.
#[derive(Resource, Default)]
struct LoginInFlight(bool);

/// The currently selected spellcard index (None = movement mode).
#[derive(Resource, Default)]
struct SelectedCard(Option<u32>);

/// Class of the entity the spellbook was built for; triggers repopulation.
#[derive(Resource, Default)]
struct ActiveClass(Option<u32>);

// ---------- Camera ----------

/// Pan target, zoom, and follow state. The iso projection lives in world
/// coordinates; the camera transform maps world → screen.
#[derive(Resource)]
struct GameCamera {
    target: Vec2,
    zoom: f32,
    follow: bool,
}

impl Default for GameCamera {
    fn default() -> Self {
        // Grid world span: x -288..288, y 0..288; center it.
        Self {
            target: Vec2::new(0.0, 144.0),
            zoom: 1.0,
            follow: true,
        }
    }
}

#[derive(Component)]
struct MainCamera;

fn setup_camera(mut commands: Commands) {
    commands.insert_resource(GameCamera::default());
    commands.spawn((Camera2d::default(), MainCamera));
}

fn camera_system(
    time: Res<Time>,
    camera: Res<GameCamera>,
    projection: Res<WorldProjection>,
    player: Res<PlayerCharacter>,
    mut cam_q: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let Ok((mut transform, mut projection_comp)) = cam_q.single_mut() else {
        return;
    };
    let Projection::Orthographic(proj) = &mut *projection_comp else {
        return;
    };
    // Follow the chosen character while it is alive; otherwise the active
    // player entity. Disabled when manual-panned or the battle is over.
    let mut desired = camera.target;
    if camera.follow && projection.winner.is_none() {
        let chosen = player.0.and_then(|class| {
            projection
                .entities
                .values()
                .find(|e| e.class == class && e.alive)
        });
        if let Some(e) = chosen.or_else(|| active_player(&projection)) {
            if let Some(pos) = &e.pos {
                desired = grid_to_world(pos.x, pos.y).truncate();
            }
        }
    }
    // Exponential smoothing toward the desired position.
    let t = 1.0 - (-8.0 * time.delta_secs()).exp();
    transform.translation = transform.translation.lerp(desired.extend(0.0), t);
    proj.scale = camera.zoom;
    // Clamp so the grid can't leave the view (window is 1280x720).
    let half = Vec2::new(640.0, 360.0) / camera.zoom + Vec2::splat(160.0);
    transform.translation.x = transform.translation.x.clamp(-half.x, half.x);
    transform.translation.y = transform
        .translation
        .y
        .clamp(144.0 - half.y, 144.0 + half.y);
}

fn camera_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel_events: EventReader<MouseWheel>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform)>,
    mut cam: ResMut<GameCamera>,
    touches: Res<Touches>,
    mut pinch_prev: Local<Option<(Vec2, Vec2)>>,
) {
    const PAN: f32 = 420.0; // world units per second
    let mut dir = Vec2::ZERO;
    if keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW) {
        dir.y += 1.0;
    }
    if keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS) {
        dir.y -= 1.0;
    }
    if keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD) {
        dir.x += 1.0;
    }
    if dir != Vec2::ZERO {
        cam.follow = false; // manual pan disables follow
        cam.target += dir.normalize() * PAN * time.delta_secs();
    }
    if keys.just_pressed(KeyCode::KeyF) {
        cam.follow = !cam.follow;
    }

    // Zoom toward the cursor: keep the world point under the cursor fixed.
    if let Some(scroll) = wheel_events.read().last() {
        let new_zoom = (cam.zoom * (1.0 + scroll.y * 0.1)).clamp(0.5, 2.0);
        if let Some(cursor) = window.cursor_position() {
            if let Ok(world_before) = camera.0.viewport_to_world_2d(camera.1, cursor) {
                let k = new_zoom / cam.zoom;
                cam.target = world_before - (world_before - cam.target) * k;
            }
        }
        cam.zoom = new_zoom;
    }

    // Touch: one-finger drag pans, two-finger pinch zooms around the midpoint.
    let active: Vec<(u64, Vec2)> = touches.iter().map(|t| (t.id(), t.position())).collect();
    match active.len() {
        1 => {
            *pinch_prev = None;
            let touch = touches.iter().next().unwrap();
            // Ignore sub-slop jitter so taps don't nudge the camera.
            if touch.distance().length() >= touch::TAP_SLOP {
                let delta = touch.position() - touch.previous_position();
                if delta != Vec2::ZERO {
                    let zoom = cam.zoom;
                    cam.follow = false;
                    cam.target -= delta / zoom;
                }
            }
        }
        2 => {
            let (a, b) = (active[0].1, active[1].1);
            let (dist, mid) = (a.distance(b), (a + b) / 2.0);
            if let Some((prev_a, prev_b)) = *pinch_prev {
                let prev_dist = prev_a.distance(prev_b);
                if prev_dist > 0.0 && dist > 0.0 {
                    let zoom = cam.zoom * (dist / prev_dist);
                    cam.follow = false;
                    cam.zoom = zoom.clamp(0.5, 2.0);
                }
                let zoom = cam.zoom;
                cam.target -= (mid - (prev_a + prev_b) / 2.0) / zoom;
            }
            *pinch_prev = Some((a, b));
        }
        _ => *pinch_prev = None,
    }
}

// ---------- Grid + highlights ----------

#[derive(Component)]
struct GridHighlight {
    gx: i32,
    gy: i32,
}

#[derive(Component)]
struct ActiveReticle;

fn setup_grid(mut commands: Commands) {
    let light = Color::srgb(0.12, 0.13, 0.10);
    let dark = Color::srgb(0.09, 0.10, 0.08);
    for x in 0..GRID_W {
        for z in 0..GRID_H {
            let color = if (x + z) % 2 == 0 { light } else { dark };
            let pos = grid_to_world(x as i32, z as i32);
            commands.spawn((
                Sprite {
                    color,
                    custom_size: Some(Vec2::new(TILE_W * 0.9, TILE_H * 0.9)),
                    anchor: Anchor::Center,
                    ..default()
                },
                Transform::from_translation(pos),
            ));

            // Transparent overlay used by `mouse_and_highlights`.
            commands.spawn((
                GridHighlight {
                    gx: x as i32,
                    gy: z as i32,
                },
                Sprite {
                    color: Color::srgba(1.0, 1.0, 1.0, 0.0),
                    custom_size: Some(Vec2::new(TILE_W * 0.92, TILE_H * 0.92)),
                    anchor: Anchor::Center,
                    ..default()
                },
                Transform::from_translation(pos + Vec3::Z * 0.005),
            ));
        }
    }

    // Diamond outline under the active unit, positioned by `update_reticle`.
    commands.spawn((
        ActiveReticle,
        Sprite {
            color: Color::srgba(0.9, 0.8, 0.2, 0.0),
            custom_size: Some(Vec2::new(TILE_W * 0.8, TILE_W * 0.8)),
            anchor: Anchor::Center,
            ..default()
        },
        Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
    ));
}

/// World position of a grid cell. Z carries the iso draw order so lower rows
/// (larger gx+gy) render on top; layer bases are kept within one 0.01 step so
/// cross-row overlap sorts correctly (adjacent diamonds overlap on screen).
fn grid_to_world(gx: i32, gy: i32) -> Vec3 {
    Vec3::new(
        (gx - gy) as f32 * TILE_W / 2.0,
        (gx + gy) as f32 * TILE_H / 2.0,
        tile_z(gx, gy, 0.0),
    )
}

fn tile_z(gx: i32, gy: i32, layer: f32) -> f32 {
    layer + (gx + gy) as f32 * 0.01
}

/// Inverse of `grid_to_world` (world space → grid cell). Screen → world is the
/// camera's job (`viewport_to_world_2d`); this only inverts the iso projection.
fn world_to_grid(world: Vec2) -> Option<core::Coord> {
    let gx = (world.x / (TILE_W / 2.0) + world.y / (TILE_H / 2.0)) / 2.0;
    let gy = (world.y / (TILE_H / 2.0) - world.x / (TILE_W / 2.0)) / 2.0;
    let cell = core::Coord::new(gx.round() as i32, gy.round() as i32);
    core::in_bounds(cell, (GRID_W as i32, GRID_H as i32)).then_some(cell)
}

#[test]
fn iso_transform_roundtrips_every_cell() {
    for gx in 0..GRID_W as i32 {
        for gy in 0..GRID_H as i32 {
            let cell = core::Coord::new(gx, gy);
            assert_eq!(world_to_grid(grid_to_world(gx, gy).truncate()), Some(cell));
        }
    }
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

// ---------- Input ----------

fn gcoord(c: &hakurei_server::world::Coord) -> core::Coord {
    core::Coord::new(c.x, c.y)
}

fn wcoord(c: core::Coord) -> hakurei_server::world::Coord {
    hakurei_server::world::Coord { x: c.x, y: c.y }
}

/// True when the entity is controlled by a human (not the server AI).
fn is_player(faction: u32) -> bool {
    faction != core::FACTION_MOUNTAIN
}

/// The active entity if it is player-controlled.
fn active_player(proj: &WorldProjection) -> Option<&hakurei_server::world::EntityState> {
    let entity = proj.entities.get(&proj.active_entity)?;
    is_player(entity.faction).then_some(entity)
}

/// Occupancy over the client projection (living entities only).
fn occupied(proj: &WorldProjection, cell: core::Coord) -> bool {
    proj.entities.values().any(|e| {
        e.alive
            && e.pos
                .as_ref()
                .is_some_and(|p| p.x == cell.x && p.y == cell.y)
    })
}

fn send_move(net: &NetCommands, actor: u32, path: Vec<core::Coord>) {
    if path.is_empty() {
        return;
    }
    let _ = net.0.send(Command {
        kind: Some(hakurei_server::world::command::Kind::Move(Move {
            actor,
            path: path.iter().copied().map(wcoord).collect(),
        })),
    });
}

fn send_cast(net: &NetCommands, caster: u32, card_index: u32, target: core::Coord) {
    let _ = net.0.send(Command {
        kind: Some(hakurei_server::world::command::Kind::ApplySpellcard(
            ApplySpellcard {
                caster,
                card_index,
                target: Some(wcoord(target)),
            },
        )),
    });
}

fn handle_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    net: Res<NetCommands>,
    mut selected: ResMut<SelectedCard>,
    projection: Res<WorldProjection>,
) {
    if keys.just_pressed(KeyCode::Space) && active_player(&projection).is_some() {
        let _ = net.0.send(Command {
            kind: Some(hakurei_server::world::command::Kind::EndTurn(EndTurn {})),
        });
    }

    if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Digit0) {
        selected.0 = None;
    }
    let card_index = if keys.just_pressed(KeyCode::Digit1) {
        Some(0u32)
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some(1)
    } else if keys.just_pressed(KeyCode::Digit3) {
        Some(2)
    } else {
        None
    };
    if let Some(idx) = card_index {
        selected.0 = Some(idx);
    }
}

fn mouse_and_highlights(
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform)>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut touch_clicks: ResMut<TouchClicks>,
    ui_changed: Query<&Interaction, Changed<Interaction>>,
    net: Res<NetCommands>,
    projection: Res<WorldProjection>,
    mut selected: ResMut<SelectedCard>,
    mut tiles: Query<(&GridHighlight, &mut Sprite)>,
    focus: Query<&RelativeCursorPosition>,
) {
    // A touch tap becomes a click; the cursor (or live touch) drives hover.
    let tap = touch_clicks.0.pop();
    let hover: Option<core::Coord> = window
        .cursor_position()
        .or_else(|| touches.first_pressed_position())
        .or(tap)
        .and_then(|cursor| camera.0.viewport_to_world_2d(camera.1, cursor).ok())
        .and_then(world_to_grid);

    // Derive highlight sets.
    let mut move_cells: Vec<core::Coord> = Vec::new();
    let mut range_cells: Vec<core::Coord> = Vec::new();
    let mut active_pos: Option<core::Coord> = None;

    if projection.winner.is_none() {
        if let Some(entity) = active_player(&projection) {
            let pos = entity
                .pos
                .clone()
                .unwrap_or(hakurei_server::world::Coord { x: 0, y: 0 });
            active_pos = Some(gcoord(&pos));
            if let Some(idx) = selected.0 {
                let cards = core::spellcards_for_class(entity.class);
                if let Some(card) = cards.get(idx as usize) {
                    if entity.ap >= card.ap_cost {
                        let a = gcoord(&pos);
                        for gx in 0..GRID_W as i32 {
                            for gy in 0..GRID_H as i32 {
                                let cell = core::Coord::new(gx, gy);
                                if core::chebyshev(a, cell) <= card.range {
                                    range_cells.push(cell);
                                }
                            }
                        }
                    }
                }
            } else if entity.mp > 0 {
                move_cells = core::reachable_cells(
                    gcoord(&pos),
                    entity.mp,
                    |c| occupied(&projection, c),
                    (GRID_W as i32, GRID_H as i32),
                );
            }
        }
    }

    // Paint the highlight tiles.
    for (tile, mut sprite) in &mut tiles {
        let cell = core::Coord::new(tile.gx, tile.gy);
        let color = if Some(cell) == hover {
            Color::srgba(1.0, 1.0, 1.0, 0.35)
        } else if move_cells.contains(&cell) && cell != active_pos.unwrap_or(cell) {
            Color::srgba(0.3, 0.8, 0.4, 0.25)
        } else if range_cells.contains(&cell) {
            Color::srgba(0.9, 0.8, 0.2, 0.25)
        } else {
            Color::srgba(1.0, 1.0, 1.0, 0.0)
        };
        sprite.color = color;
    }

    if buttons.just_pressed(MouseButton::Right) {
        selected.0 = None;
    }

    // Clicks over UI (spellbook, end-turn button) never reach the board. A
    // touch tap that lands on a button changes that button's Interaction this
    // frame (Pressed -> None), so any changed UI node vetoes the board tap.
    let touch_click = tap.is_some();
    let over_ui_mouse = focus.iter().any(|rel| rel.mouse_over());
    let click = if touch_click {
        ui_changed.iter().next().is_none()
    } else {
        // On touchscreens winit also synthesizes mouse clicks; ignore the
        // mouse press when a touch was just released so each tap fires once.
        buttons.just_pressed(MouseButton::Left) && !touches.any_just_released() && !over_ui_mouse
    };
    if click && projection.winner.is_none() {
        let Some(target) = hover else { return };
        if let Some(entity) = active_player(&projection) {
            let start = entity
                .pos
                .clone()
                .map(|p| gcoord(&p))
                .unwrap_or(core::Coord::new(0, 0));
            if let Some(idx) = selected.0 {
                let cards = core::spellcards_for_class(entity.class);
                if let Some(card) = cards.get(idx as usize) {
                    if entity.ap >= card.ap_cost && core::chebyshev(start, target) <= card.range {
                        send_cast(&net, projection.active_entity, idx, target);
                    }
                }
            } else {
                let path = core::pathfind(
                    start,
                    target,
                    entity.mp,
                    |c| occupied(&projection, c),
                    (GRID_W as i32, GRID_H as i32),
                );
                if let Some(path) = path {
                    send_move(&net, projection.active_entity, path);
                }
            }
        }
    }
}

// ---------- Entity sprite sync ----------

#[derive(Component)]
struct EntitySprite {
    id: u32,
}

#[derive(Component)]
struct HpBarFg {
    entity_id: u32,
}

#[derive(Component)]
struct HpText {
    entity_id: u32,
}

/// Texture handles per class, loaded from `hakurei-app/assets/sprites/`.
/// The client falls back to faction-colored squares until the image asset is
/// available (missing files simply stay colored).
#[derive(Resource)]
struct SpriteSheets {
    by_class: [Handle<Image>; 3],
}

fn load_sprite_sheets(asset_server: &AssetServer) -> SpriteSheets {
    SpriteSheets {
        by_class: [
            asset_server.load("sprites/reimu.png"),
            asset_server.load("sprites/marisa.png"),
            asset_server.load("sprites/cirno.png"),
        ],
    }
}

fn sync_entities(
    mut commands: Commands,
    projection: Res<WorldProjection>,
    mut sprites: Query<
        (Entity, &mut Transform, &mut Sprite, &EntitySprite),
        (Without<HpBarFg>, Without<HpText>),
    >,
    mut hp_bars: Query<
        (Entity, &mut Transform, &mut Sprite, &HpBarFg),
        (Without<EntitySprite>, Without<HpText>),
    >,
    mut hp_texts: Query<
        (Entity, &mut Transform, &mut Text2d, &HpText),
        (Without<EntitySprite>, Without<HpBarFg>),
    >,
    sheets: Option<Res<SpriteSheets>>,
    assets: Option<Res<Assets<Image>>>,
) {
    if projection.entities.is_empty() {
        return;
    }

    // Despawn sprites whose entity left the world or died.
    let alive_ids: Vec<u32> = projection
        .entities
        .iter()
        .filter(|(_, e)| e.alive)
        .map(|(&id, _)| id)
        .collect();
    for (e, _, _, sprite) in &sprites {
        if !alive_ids.contains(&sprite.id) {
            commands.entity(e).despawn();
        }
    }
    for (e, _, _, bar) in &hp_bars {
        if !alive_ids.contains(&bar.entity_id) {
            commands.entity(e).despawn();
        }
    }
    for (e, _, _, text) in &hp_texts {
        if !alive_ids.contains(&text.entity_id) {
            commands.entity(e).despawn();
        }
    }

    for (&id, entity) in &projection.entities {
        if !entity.alive {
            continue;
        }
        let pos = entity
            .pos
            .clone()
            .unwrap_or(hakurei_server::world::Coord { x: 0, y: 0 });
        let world_pos = grid_to_world(pos.x, pos.y);
        let is_active = id == projection.active_entity;
        let is_frozen = projection.frozen_entities.contains(&id);
        let hp_frac = entity.hp as f32 / entity.max_hp.max(1) as f32;

        // Frozen entities get a blue tint; rejected active entity flashes red.
        let mut color = faction_color(entity.faction);
        if is_frozen {
            color = Color::srgb(0.4, 0.6, 1.0);
        }
        if projection.flash_rejected && is_active {
            color = Color::srgb(1.0, 0.1, 0.1);
        }

        let existing = sprites.iter_mut().find(|(_, _, _, s)| s.id == id);

        if let Some((_, mut transform, mut sprite, _)) = existing {
            transform.translation = world_pos + Vec3::Z * 0.5;
            sprite.color = color;
            // Swap in the class texture once it has loaded.
            if let (Some(sheets), Some(assets)) = (&sheets, &assets) {
                if let Some(handle) = sheets.by_class.get(entity.class as usize) {
                    if assets.get(handle).is_some() {
                        sprite.image = handle.clone();
                    }
                }
            }
        } else {
            let scale = if is_active { 1.1 } else { 1.0 };
            let mut sprite = Sprite {
                color,
                custom_size: Some(Vec2::splat(TILE_W * 0.5 * scale)),
                anchor: Anchor::Center,
                ..default()
            };
            if let (Some(sheets), Some(assets)) = (&sheets, &assets) {
                if let Some(handle) = sheets.by_class.get(entity.class as usize) {
                    if assets.get(handle).is_some() {
                        sprite.image = handle.clone();
                    }
                }
            }
            commands.spawn((
                EntitySprite { id },
                sprite,
                Transform::from_translation(world_pos + Vec3::Z * 0.5),
            ));

            // HP bar foreground (green→red by fraction).
            let hp_color = hp_bar_color(hp_frac);
            commands.spawn((
                HpBarFg { entity_id: id },
                Sprite {
                    color: hp_color,
                    custom_size: Some(Vec2::new(TILE_W * 0.5, 4.0)),
                    anchor: Anchor::Center,
                    ..default()
                },
                Transform::from_translation(Vec3::new(
                    world_pos.x,
                    world_pos.y + TILE_H * 0.7,
                    tile_z(pos.x, pos.y, 0.6),
                )),
            ));

            // HP number above the bar.
            commands.spawn((
                HpText { entity_id: id },
                Text2d::new(format!("{}", entity.hp)),
                TextFont {
                    font_size: 12.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.95, 0.95)),
                TextLayout::new_with_justify(JustifyText::Center),
                Transform::from_translation(Vec3::new(
                    world_pos.x,
                    world_pos.y + TILE_H * 0.95,
                    tile_z(pos.x, pos.y, 0.7),
                )),
            ));
        }
    }

    // Sync HP bar widths + colors and HP text.
    for entity_id in &alive_ids {
        let Some(entity) = projection.entities.get(entity_id) else {
            continue;
        };
        let pos = entity
            .pos
            .clone()
            .unwrap_or(hakurei_server::world::Coord { x: 0, y: 0 });
        let world_pos = grid_to_world(pos.x, pos.y);
        let hp_frac = entity.hp as f32 / entity.max_hp.max(1) as f32;

        if let Some((_, mut transform, mut sprite, _)) = hp_bars
            .iter_mut()
            .find(|(_, _, _, b)| b.entity_id == *entity_id)
        {
            transform.translation.x = world_pos.x;
            transform.translation.y = world_pos.y + TILE_H * 0.7;
            sprite.custom_size = Some(Vec2::new(TILE_W * 0.5 * hp_frac.max(0.01), 4.0));
            sprite.color = hp_bar_color(hp_frac);
        }

        if let Some((_, mut transform, mut text, _)) = hp_texts
            .iter_mut()
            .find(|(_, _, _, t)| t.entity_id == *entity_id)
        {
            transform.translation.x = world_pos.x;
            transform.translation.y = world_pos.y + TILE_H * 0.95;
            text.0 = format!("{}", entity.hp);
        }
    }
}

fn update_reticle(
    projection: Res<WorldProjection>,
    reticle: Single<(&mut Transform, &mut Sprite), With<ActiveReticle>>,
) {
    let (mut transform, mut sprite) = reticle.into_inner();
    if let Some(entity) = projection.entities.get(&projection.active_entity) {
        if let Some(pos) = &entity.pos {
            let world = grid_to_world(pos.x, pos.y);
            transform.translation = world + Vec3::Z * 0.45;
            sprite.color = if entity.alive {
                Color::srgba(
                    0.9,
                    0.8,
                    0.2,
                    if is_player(entity.faction) { 0.8 } else { 0.35 },
                )
            } else {
                Color::srgba(0.9, 0.8, 0.2, 0.0)
            };
        }
    }
}

fn faction_color(faction: u32) -> Color {
    match faction {
        0 => Color::srgb(0.9, 0.2, 0.2),
        1 => Color::srgb(0.2, 0.7, 0.3),
        2 => Color::srgb(0.3, 0.5, 0.95),
        _ => Color::srgb(0.5, 0.5, 0.5),
    }
}

fn hp_bar_color(frac: f32) -> Color {
    if frac > 0.5 {
        Color::srgb(0.2, 0.8, 0.2)
    } else if frac > 0.25 {
        Color::srgb(0.9, 0.8, 0.1)
    } else {
        Color::srgb(0.9, 0.15, 0.15)
    }
}

fn class_name(class: u32) -> &'static str {
    match class {
        0 => "Reimu",
        1 => "Marisa",
        2 => "Cirno",
        _ => "???",
    }
}

fn faction_name(faction: u32) -> &'static str {
    match faction {
        0 => "Hakurei",
        1 => "Forest of Magic",
        2 => "Youkai Mountain",
        _ => "???",
    }
}

// ---------- Tactical UI ----------

#[derive(Component)]
struct UiTurnBanner;

#[derive(Component)]
struct UiUnitName;

#[derive(Component)]
struct UiUnitHpText;

#[derive(Component)]
struct UiUnitApText;

#[derive(Component)]
struct UiUnitMpText;

#[derive(Component)]
struct UiHpFill;

#[derive(Component)]
struct UiApFill;

#[derive(Component)]
struct UiMpFill;

#[derive(Component)]
struct UiSpellbook;

#[derive(Component)]
struct EndTurnButton;

#[derive(Component)]
struct PlayAgainButton;

#[derive(Component)]
struct ReturnToWorldButton;

#[derive(Component)]
struct CardButton {
    index: u32,
}

#[derive(Component)]
struct TurnChip {
    entity: u32,
}

#[derive(Component)]
struct UiHint;

#[derive(Component)]
struct UiWinnerOverlay;

#[derive(Component)]
struct UiWinnerText;

fn setup_ui(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(load_sprite_sheets(&asset_server));

    commands
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        })
        .with_children(|root| {
            // Top bar: turn banner + turn-order strip.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(8.0),
                    left: Val::Px(8.0),
                    right: Val::Px(8.0),
                    height: Val::Px(36.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    Node::default(),
                    Text::new("Waiting for server..."),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.6)),
                    UiTurnBanner,
                ));
                for id in 0..4 {
                    bar.spawn((
                        Node {
                            margin: UiRect::left(Val::Px(16.0)),
                            ..default()
                        },
                        Text::new("?"),
                        TextFont {
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        TurnChip { entity: id },
                    ));
                }
            });

            // Right panel: active unit stats.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(56.0),
                    right: Val::Px(8.0),
                    width: Val::Px(260.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(10.0)),
                    row_gap: Val::Px(6.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Node::default(),
                    Text::new("—"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    UiUnitName,
                ));

                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node::default(),
                            Text::new("HP"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        ));
                        row.spawn(Node {
                            width: Val::Px(FULL_BAR),
                            height: Val::Px(14.0),
                            margin: UiRect::axes(Val::Px(6.0), Val::Px(0.0)),
                            ..default()
                        })
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    width: Val::Px(FULL_BAR),
                                    height: Val::Px(14.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.2, 0.8, 0.2)),
                                UiHpFill,
                            ));
                        });
                        row.spawn((
                            Node::default(),
                            Text::new("0/0"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.95, 0.95)),
                            UiUnitHpText,
                        ));
                    });

                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node::default(),
                            Text::new("AP"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        ));
                        row.spawn(Node {
                            width: Val::Px(FULL_BAR),
                            height: Val::Px(14.0),
                            margin: UiRect::axes(Val::Px(6.0), Val::Px(0.0)),
                            ..default()
                        })
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    width: Val::Px(FULL_BAR),
                                    height: Val::Px(14.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.2, 0.6, 0.95)),
                                UiApFill,
                            ));
                        });
                        row.spawn((
                            Node::default(),
                            Text::new("0/0"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.95, 0.95)),
                            UiUnitApText,
                        ));
                    });

                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node::default(),
                            Text::new("MP"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.8, 0.8, 0.8)),
                        ));
                        row.spawn(Node {
                            width: Val::Px(FULL_BAR),
                            height: Val::Px(14.0),
                            margin: UiRect::axes(Val::Px(6.0), Val::Px(0.0)),
                            ..default()
                        })
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    width: Val::Px(FULL_BAR),
                                    height: Val::Px(14.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.5, 0.8, 0.2)),
                                UiMpFill,
                            ));
                        });
                        row.spawn((
                            Node::default(),
                            Text::new("0/0"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.95, 0.95)),
                            UiUnitMpText,
                        ));
                    });
            });

            // Bottom bar: spellbook + end-turn button.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(8.0),
                    left: Val::Px(8.0),
                    right: Val::Px(8.0),
                    height: Val::Px(56.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    },
                    UiSpellbook,
                ));
                bar.spawn((
                    Node {
                        margin: UiRect::left(Val::Auto),
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                        ..default()
                    },
                    Button,
                    BackgroundColor(Color::srgba(0.5, 0.2, 0.2, 0.95)),
                    Text::new("End Turn"),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    EndTurnButton,
                ));
            });

            // Hint line above the bottom bar.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(72.0),
                    left: Val::Px(12.0),
                    ..default()
                },
                Text::new(""),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.8, 0.9)),
                UiHint,
            ));

            // Winner overlay.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Visibility::Hidden,
                UiWinnerOverlay,
            ))
            .with_children(|overlay| {
                overlay.spawn((
                    Node {
                        padding: UiRect::all(Val::Px(24.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.8)),
                    Text::new(""),
                    TextFont {
                        font_size: 40.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.6)),
                    UiWinnerText,
                ));
                overlay.spawn((
                    Node {
                        margin: UiRect::top(Val::Px(16.0)),
                        padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                        ..default()
                    },
                    Button,
                    BackgroundColor(Color::srgba(0.2, 0.35, 0.2, 0.95)),
                    Text::new("Play Again"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    PlayAgainButton,
                ));
                overlay.spawn((
                    Node {
                        margin: UiRect::top(Val::Px(16.0)),
                        padding: UiRect::axes(Val::Px(20.0), Val::Px(10.0)),
                        ..default()
                    },
                    Button,
                    BackgroundColor(Color::srgba(0.2, 0.3, 0.45, 0.95)),
                    Text::new("Return to World"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.95, 0.95)),
                    ReturnToWorldButton,
                ));
            });
        });
}

fn update_ui(
    mut commands: Commands,
    projection: Res<WorldProjection>,
    selected: Res<SelectedCard>,
    mut active_class: ResMut<ActiveClass>,
    mut texts: Query<
        (
            &mut Text,
            Option<&UiTurnBanner>,
            Option<&UiUnitName>,
            Option<&UiUnitHpText>,
            Option<&UiUnitApText>,
            Option<&UiUnitMpText>,
            Option<&UiHint>,
            Option<&UiWinnerText>,
            Option<&TurnChip>,
        ),
        Without<CardButton>,
    >,
    mut fills: Query<(
        &mut Node,
        Option<&UiHpFill>,
        Option<&UiApFill>,
        Option<&UiMpFill>,
    )>,
    overlay: Single<&mut Visibility, With<UiWinnerOverlay>>,
    mut chip_colors: Query<(&mut TextColor, &TurnChip), Without<CardButton>>,
    mut card_colors: Query<(&mut BackgroundColor, &mut TextColor, &CardButton)>,
    card_buttons: Query<Entity, With<CardButton>>,
    spellbook: Single<Entity, With<UiSpellbook>>,
) {
    let active = projection.entities.get(&projection.active_entity);
    let spellbook_entity = spellbook.into_inner();

    // Repopulate the spellbook when the active class changes.
    let class = active.map(|e| e.class);
    if class != active_class.0 {
        active_class.0 = class;
        for e in card_buttons.iter() {
            commands.entity(e).despawn();
        }
        if let Some(class) = class {
            for (i, card) in core::spellcards_for_class(class).iter().enumerate() {
                commands.spawn((
                    CardButton { index: i as u32 },
                    Button,
                    Node {
                        margin: UiRect::right(Val::Px(8.0)),
                        padding: UiRect::all(Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.15, 0.15, 0.2, 0.9)),
                    Text::new(format!("{} — {} AP", card.name, card.ap_cost)),
                    TextFont {
                        font_size: 14.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.9, 0.9, 0.9)),
                    ChildOf(spellbook_entity),
                ));
            }
        }
    }

    let mut overlay_vis = overlay.into_inner();
    *overlay_vis = if projection.winner.is_some() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };

    for (mut text, banner, name, hp_text, ap_text, mp_text, hint, winner, chip) in &mut texts {
        if banner.is_some() {
            text.0 = if let Some(w) = projection.winner {
                format!("{} wins!", faction_name(w))
            } else if let Some(e) = active {
                let marker = if is_player(e.faction) { "▶" } else { "AI" };
                format!("{marker} {}'s Turn", class_name(e.class))
            } else {
                "Waiting for server...".to_string()
            };
        } else if name.is_some() {
            text.0 = active
                .map(|e| format!("{} — {}", class_name(e.class), faction_name(e.faction)))
                .unwrap_or_else(|| "—".to_string());
        } else if hp_text.is_some() {
            text.0 = active
                .map(|e| format!("{}/{}", e.hp, e.max_hp))
                .unwrap_or_default();
        } else if ap_text.is_some() {
            text.0 = active
                .map(|e| format!("{}/{}", e.ap, core::budget_for_class(e.class).0))
                .unwrap_or_default();
        } else if mp_text.is_some() {
            text.0 = active
                .map(|e| format!("{}/{}", e.mp, core::budget_for_class(e.class).1))
                .unwrap_or_default();
        } else if hint.is_some() {
            text.0 = if projection.winner.is_some() {
                "Battle over — restart the server to play again".to_string()
            } else if let Some(e) = active {
                if !is_player(e.faction) {
                    format!("{} is thinking...", class_name(e.class))
                } else if let Some(idx) = selected.0 {
                    let cards = core::spellcards_for_class(e.class);
                    match cards.get(idx as usize) {
                        Some(card) if e.ap < card.ap_cost => {
                            format!("Not enough AP for {}", card.name)
                        }
                        Some(card) => format!("Click a highlighted cell to cast {}", card.name),
                        None => String::new(),
                    }
                } else if e.mp == 0 {
                    "No MP left — cast a spell or end your turn".to_string()
                } else {
                    "Click a highlighted cell to move · 1/2/3 or buttons select a spellcard · Space ends turn"
                        .to_string()
                }
            } else {
                "Waiting for server...".to_string()
            };
        } else if winner.is_some() {
            text.0 = projection
                .winner
                .map(|w| format!("{} wins!", faction_name(w)))
                .unwrap_or_default();
        } else if let Some(chip) = chip {
            text.0 = match projection.entities.get(&chip.entity) {
                Some(e) if !e.alive => format!("✕ {}", class_name(e.class)),
                Some(e) => class_name(e.class).to_string(),
                None => "?".to_string(),
            };
            if projection.active_entity == chip.entity {
                text.0 = format!("▶ {}", text.0);
            }
        }
    }

    for (mut node, hp_fill, ap_fill, mp_fill) in &mut fills {
        let width = |frac: f32| Val::Px(FULL_BAR * frac.clamp(0.0, 1.0));
        if hp_fill.is_some() {
            node.width = width(
                active
                    .map(|e| e.hp as f32 / e.max_hp.max(1) as f32)
                    .unwrap_or(0.0),
            );
        } else if ap_fill.is_some() {
            node.width = width(
                active
                    .map(|e| e.ap as f32 / core::budget_for_class(e.class).0.max(1) as f32)
                    .unwrap_or(0.0),
            );
        } else if mp_fill.is_some() {
            node.width = width(
                active
                    .map(|e| e.mp as f32 / core::budget_for_class(e.class).1.max(1) as f32)
                    .unwrap_or(0.0),
            );
        }
    }

    for (mut color, chip) in &mut chip_colors {
        color.0 = match projection.entities.get(&chip.entity) {
            Some(e) if e.alive => Color::srgb(0.8, 0.8, 0.8),
            _ => Color::srgb(0.4, 0.4, 0.4),
        };
        if projection.active_entity == chip.entity {
            color.0 = Color::srgb(1.0, 1.0, 1.0);
        }
    }

    if let Some(entity) = active {
        let cards = core::spellcards_for_class(entity.class);
        for (mut bg, mut color, btn) in &mut card_colors {
            if let Some(card) = cards.get(btn.index as usize) {
                let affordable = entity.ap >= card.ap_cost;
                let is_sel = selected.0 == Some(btn.index);
                bg.0 = if is_sel {
                    Color::srgba(0.5, 0.45, 0.15, 0.95)
                } else if affordable {
                    Color::srgba(0.15, 0.2, 0.35, 0.9)
                } else {
                    Color::srgba(0.12, 0.12, 0.14, 0.9)
                };
                color.0 = if affordable {
                    Color::srgb(0.95, 0.95, 0.9)
                } else {
                    Color::srgb(0.5, 0.5, 0.5)
                };
            }
        }
    }
}

fn ui_buttons(
    mut buttons: Query<(&Interaction, &CardButton), Changed<Interaction>>,
    end_turn: Query<&Interaction, (With<EndTurnButton>, Changed<Interaction>)>,
    play_again: Query<&Interaction, (With<PlayAgainButton>, Changed<Interaction>)>,
    return_to_world: Query<&Interaction, (With<ReturnToWorldButton>, Changed<Interaction>)>,
    mut selected: ResMut<SelectedCard>,
    net: Res<NetCommands>,
    reset: Res<ResetCommands>,
    mut next: ResMut<NextState<AppState>>,
) {
    for (interaction, card) in &mut buttons {
        if *interaction == Interaction::Pressed {
            selected.0 = Some(card.index);
        }
    }
    if end_turn.single().is_ok_and(|i| *i == Interaction::Pressed) {
        let _ = net.0.send(Command {
            kind: Some(hakurei_server::world::command::Kind::EndTurn(EndTurn {})),
        });
    }
    if play_again
        .single()
        .is_ok_and(|i| *i == Interaction::Pressed)
    {
        let _ = reset.0.send(());
    }
    if return_to_world
        .single()
        .is_ok_and(|i| *i == Interaction::Pressed)
    {
        // Reset the battle so the next entry starts fresh; the net task
        // reconnects and queues the new snapshot for the next instance.
        let _ = reset.0.send(());
        next.set(AppState::World);
    }
}

// ---------- Spellcast VFX ----------

#[derive(Component)]
struct SpellcastVfx {
    timer: Timer,
}

fn spawn_spellcast_vfx(commands: &mut Commands, pos: Vec3) {
    commands.spawn((
        SpellcastVfx {
            timer: Timer::from_seconds(0.5, TimerMode::Once),
        },
        Sprite {
            color: Color::srgb(0.9, 0.8, 0.2).with_alpha(0.6),
            custom_size: Some(Vec2::splat(TILE_W * 0.3)),
            anchor: Anchor::Center,
            ..default()
        },
        Transform::from_translation(pos + Vec3::Z * 5.0),
    ));
}

/// Advance VFX: expand ring, fade out, despawn when expired.
/// Also clears the rejected flash flag after one frame.
fn advance_vfx(
    time: Res<Time>,
    mut commands: Commands,
    mut vfx: Query<(Entity, &mut SpellcastVfx, &mut Sprite, &mut Transform)>,
    mut projection: ResMut<WorldProjection>,
) {
    projection.flash_rejected = false;

    for (entity, mut vfx_comp, mut sprite, mut transform) in vfx.iter_mut() {
        vfx_comp.timer.tick(time.delta());
        let frac = vfx_comp.timer.fraction();
        // Expand from 0.3× to 1.5× tile width; fade alpha.
        let scale = 0.3 + frac * 1.2;
        transform.scale = Vec3::splat(scale);
        let mut col = sprite.color;
        col.set_alpha((1.0 - frac) * 0.6);
        sprite.color = col;

        if vfx_comp.timer.finished() {
            commands.entity(entity).despawn();
        }
    }
}

// ---------- Floating damage text ----------

#[derive(Component)]
struct FloatingText {
    timer: Timer,
}

fn spawn_floating_text(commands: &mut Commands, pos: Vec3, text: String, color: Color) {
    commands.spawn((
        FloatingText {
            timer: Timer::from_seconds(0.8, TimerMode::Once),
        },
        Text2d::new(text),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(color),
        TextLayout::new_with_justify(JustifyText::Center),
        Transform::from_translation(pos + Vec3::Z * 6.0),
    ));
}

fn advance_floaters(
    time: Res<Time>,
    mut commands: Commands,
    mut floaters: Query<(Entity, &mut FloatingText, &mut TextColor, &mut Transform)>,
) {
    for (entity, mut floater, mut color, mut transform) in floaters.iter_mut() {
        floater.timer.tick(time.delta());
        transform.translation.y += 24.0 * time.delta_secs();
        color.0.set_alpha((1.0 - floater.timer.fraction()).max(0.0));
        if floater.timer.finished() {
            commands.entity(entity).despawn();
        }
    }
}
