//! Camera plugin: pan/zoom/follow state and the 2D camera entity.

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;

use crate::PlayerCharacter;
use crate::battle_input::active_player;
use crate::grid::grid_to_world;
use crate::resources::WorldProjection;

/// Iso tile metrics shared across board rendering (kept in one place).
pub const TILE_W: f32 = 64.0;
pub const TILE_H: f32 = 32.0;
pub const GRID_W: usize = 10;
pub const GRID_H: usize = 10;

// ---------- Camera ----------

/// Pan target, zoom, and follow state. The iso projection lives in world
/// coordinates; the camera transform maps world → screen.
#[derive(Resource)]
pub(crate) struct GameCamera {
    pub(crate) target: Vec2,
    pub(crate) zoom: f32,
    pub(crate) follow: bool,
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
pub(crate) struct MainCamera;

pub(crate) fn setup_camera(mut commands: Commands) {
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
            if touch.distance().length() >= crate::touch::TAP_SLOP {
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

pub(crate) struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_camera).add_systems(
            Update,
            (camera_input, camera_system).run_if(in_state(crate::AppState::Battle)),
        );
    }
}
