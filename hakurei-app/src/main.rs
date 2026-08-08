//! Hakurei thin-client — a Bevy 2D viewer driven by server Watch deltas.
//!
//! Architecture (ADR-005): the client holds a read-only projection rebuilt from
//! Watch deltas; it never holds authoritative state. A background tokio runtime
//! owns the gRPC connection. Bevy systems communicate via channels.
//!
//! Controls (controlling entity 0 — Reimu):
//! - Arrow keys / WASD: move one cell
//! - Space: end turn
//! - 1/2/3: cast spellcard 0/1/2 at entity 1's current position

use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::time::{Time, Timer, TimerMode};
use hakurei_server::world::{Command, EndTurn, Event, Move};
use tokio::sync::mpsc;

mod net;
use net::{NetCommands, ProjectionUpdate, WorldProjection, spawn_net_task};

const TILE_W: f32 = 64.0;
const TILE_H: f32 = 32.0;
const ISO_OFFSET_X: f32 = 320.0;
const ISO_OFFSET_Y: f32 = 120.0;
const GRID_W: usize = 10;
const GRID_H: usize = 10;

fn main() {
    let addr =
        std::env::var("HAKUREI_SERVER").unwrap_or_else(|_| "http://127.0.0.1:50051".to_string());

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Command>();
    let (update_tx, update_rx) = mpsc::unbounded_channel::<ProjectionUpdate>();

    spawn_net_task(addr, cmd_rx, update_tx);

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

    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Hakurei".into(),
                        resolution: (640., 640.).into(),
                        ..default()
                    }),
                    ..default()
                })
                .set(render_plugin),
        )
        .insert_resource(ClearColor(Color::srgb(0.06, 0.07, 0.09)))
        .insert_resource(NetCommands(cmd_tx))
        .insert_resource(WorldProjection::default())
        .insert_resource(NetUpdates(update_rx))
        .add_systems(Startup, setup_camera)
        .add_systems(Startup, setup_grid)
        .add_systems(Update, drain_updates)
        .add_systems(Update, handle_keyboard)
        .add_systems(Update, sync_entities)
        .add_systems(Startup, setup_hud)
        .add_systems(Update, update_hud)
        .add_systems(Update, advance_vfx)
        .run();
}

#[derive(Resource)]
struct NetUpdates(mpsc::UnboundedReceiver<ProjectionUpdate>);

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2d::default());
}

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
        }
    }
}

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
                projection.entities.clear();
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
                }
                proj.tick += 1;
            }
            Kind::Damage(d) => {
                if let Some(entity) = proj.entities.get_mut(&d.target) {
                    entity.hp = entity.hp.saturating_sub(d.amount);
                }
            }
            Kind::TurnEnded(t) => {
                proj.active_entity = t.next_entity;
                proj.tick += 1;
            }
            Kind::Stepped(_) => {
                proj.tick += 1;
            }
            Kind::SpellCast(sc) => {
                if let Some(target) = &sc.target {
                    let world_pos = grid_to_world(target.x, target.y);
                    spawn_spellcast_vfx(commands, world_pos);
                }
            }
            Kind::StatusApplied(sa) => {
                if sa.status.contains("Frozen") {
                    proj.frozen_entities.insert(sa.target);
                }
            }
            Kind::Rejected(_) => {
                proj.flash_rejected = true;
            }
        }
    }
}

fn handle_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    net: Res<NetCommands>,
    projection: Res<WorldProjection>,
) {
    let dx_dy = if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        Some((0i32, -1))
    } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        Some((0, 1))
    } else if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        Some((-1, 0))
    } else if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        Some((1, 0))
    } else {
        None
    };

    if let Some((dx, dy)) = dx_dy {
        let _ = net.0.send(Command {
            kind: Some(hakurei_server::world::command::Kind::Move(Move {
                actor: 0,
                path: vec![hakurei_server::world::Coord { x: dx, y: dy }],
            })),
        });
    }

    if keys.just_pressed(KeyCode::Space) {
        let _ = net.0.send(Command {
            kind: Some(hakurei_server::world::command::Kind::EndTurn(EndTurn {})),
        });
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
        let target = projection
            .entities
            .get(&1)
            .and_then(|e| e.pos.as_ref())
            .map(|p| hakurei_server::world::Coord { x: p.x, y: p.y })
            .unwrap_or(hakurei_server::world::Coord { x: 5, y: 5 });
        let _ = net.0.send(Command {
            kind: Some(hakurei_server::world::command::Kind::ApplySpellcard(
                hakurei_server::world::ApplySpellcard {
                    caster: 0,
                    card_index: idx,
                    target: Some(target),
                },
            )),
        });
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

fn sync_entities(
    mut commands: Commands,
    projection: Res<WorldProjection>,
    mut sprites: Query<(Entity, &mut Transform, &mut Sprite, &EntitySprite), Without<HpBarFg>>,
    mut hp_bars: Query<(Entity, &mut Transform, &mut Sprite, &HpBarFg), Without<EntitySprite>>,
) {
    if projection.entities.is_empty() {
        return;
    }

    // Despawn sprites whose entity left the world.
    let alive_ids: Vec<u32> = projection.entities.keys().copied().collect();
    for (e, _, _, sprite) in &sprites {
        if !alive_ids.contains(&sprite.id) {
            commands.entity(e).despawn();
        }
    }

    for (&id, entity) in &projection.entities {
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
            transform.translation = world_pos;
            sprite.color = color;
        } else {
            let scale = if is_active { 1.1 } else { 1.0 };
            commands.spawn((
                EntitySprite { id },
                Sprite {
                    color,
                    custom_size: Some(Vec2::splat(TILE_W * 0.5 * scale)),
                    anchor: Anchor::Center,
                    ..default()
                },
                Transform::from_translation(world_pos),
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
                Transform::from_xyz(world_pos.x, world_pos.y + TILE_H * 0.7, 1.0),
            ));
        }
    }

    // Sync HP bar widths + colors.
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
    }
}

fn grid_to_world(gx: i32, gy: i32) -> Vec3 {
    let x = (gx - gy) as f32 * TILE_W / 2.0 + ISO_OFFSET_X;
    let y = (gx + gy) as f32 * TILE_H / 2.0 + ISO_OFFSET_Y;
    Vec3::new(x, y, 2.0)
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

// ---------- AP/MP budget HUD ----------

#[derive(Component)]
struct BudgetHud;

fn setup_hud(mut commands: Commands) {
    commands.spawn((
        Text2d::new("AP: — MP: —"),
        TextFont {
            font_size: 20.0,
            ..default()
        },
        TextColor(Color::srgb(0.9, 0.9, 0.9)),
        Transform::from_xyz(10.0, 460.0, 10.0),
        BudgetHud,
    ));
}

fn update_hud(projection: Res<WorldProjection>, mut hud: Single<&mut Text2d, With<BudgetHud>>) {
    if let Some(entity) = projection.entities.get(&projection.active_entity) {
        let class = match entity.class {
            0 => "Reimu",
            1 => "Marisa",
            2 => "Cirno",
            _ => "???",
        };
        hud.0 = format!("{class} — AP: {} MP: {}", entity.ap, entity.mp);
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
