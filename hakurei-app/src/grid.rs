//! Board grid: iso tile bases, highlight overlays, coordinate mapping.

use bevy::prelude::*;
use bevy::sprite::Anchor;
use hakurei_core::world as core;

use crate::camera::{GRID_H, GRID_W, TILE_H, TILE_W};

// ---------- Grid + highlights ----------

#[derive(Component)]
pub(crate) struct GridHighlight {
    pub(crate) gx: i32,
    pub(crate) gy: i32,
}

#[derive(Component)]
pub(crate) struct ActiveReticle;

pub(crate) fn setup_grid(mut commands: Commands) {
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
pub(crate) fn grid_to_world(gx: i32, gy: i32) -> Vec3 {
    Vec3::new(
        (gx - gy) as f32 * TILE_W / 2.0,
        (gx + gy) as f32 * TILE_H / 2.0,
        tile_z(gx, gy, 0.0),
    )
}

pub(crate) fn tile_z(gx: i32, gy: i32, layer: f32) -> f32 {
    layer + (gx + gy) as f32 * 0.01
}

/// Inverse of `grid_to_world` (world space → grid cell). Screen → world is the
/// camera's job (`viewport_to_world_2d`); this only inverts the iso projection.
pub(crate) fn world_to_grid(world: Vec2) -> Option<core::Coord> {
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

pub(crate) struct GridPlugin;

impl Plugin for GridPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_grid);
    }
}
