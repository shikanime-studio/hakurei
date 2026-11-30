//! Battle visuals: per-entity sprite sync, active reticle, spell VFX, floaters.

use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::time::{Time, Timer, TimerMode};

use crate::camera::{TILE_H, TILE_W};
use crate::grid::{ActiveReticle, grid_to_world, tile_z};
use crate::is_player;
use crate::resources::WorldProjection;

// ---------- Entity sprite sync ----------

#[derive(Component)]
pub(crate) struct EntitySprite {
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

/// Texture handles per class, served from the binary-embedded asset source
/// (`embedded://sprites/`, see `embedded_assets` — #207 acceptance box 4).
/// An installed layout needs no adjacent `assets/` directory. The client
/// falls back to faction-colored squares until the image asset is available.
#[derive(Resource)]
pub(crate) struct SpriteSheets {
    by_class: [Handle<Image>; 3],
}

pub(crate) fn load_sprite_sheets(asset_server: &AssetServer) -> SpriteSheets {
    SpriteSheets {
        by_class: [
            asset_server.load("embedded://sprites/reimu.png"),
            asset_server.load("embedded://sprites/marisa.png"),
            asset_server.load("embedded://sprites/cirno.png"),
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
            .unwrap_or(hakurei_client::world::Coord { x: 0, y: 0 });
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
            .unwrap_or(hakurei_client::world::Coord { x: 0, y: 0 });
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
            // #168 status overlay: the HP number carries a status suffix so a
            // player can read the board at a glance —
            //   ❄  frozen (locked; skips its next turn)
            //   ·  spent (acted this turn — AP and MP both empty)
            let is_frozen = projection.frozen_entities.contains(entity_id);
            let is_spent = !is_frozen && entity.ap == 0 && entity.mp == 0;
            text.0 = if is_frozen {
                format!("❄ {}", entity.hp)
            } else if is_spent {
                format!("· {}", entity.hp)
            } else {
                format!("{}", entity.hp)
            };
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

pub(crate) fn hp_bar_color(frac: f32) -> Color {
    if frac > 0.5 {
        Color::srgb(0.2, 0.8, 0.2)
    } else if frac > 0.25 {
        Color::srgb(0.9, 0.8, 0.1)
    } else {
        Color::srgb(0.9, 0.15, 0.15)
    }
}

pub(crate) fn class_name(class: u32) -> &'static str {
    match class {
        0 => "Reimu",
        1 => "Marisa",
        2 => "Cirno",
        _ => "???",
    }
}

pub(crate) fn faction_name(faction: u32) -> &'static str {
    match faction {
        0 => "Hakurei",
        1 => "Forest of Magic",
        2 => "Youkai Mountain",
        _ => "???",
    }
}

// ---------- Spellcast VFX ----------

#[derive(Component)]
pub(crate) struct SpellcastVfx {
    timer: Timer,
}

pub(crate) fn spawn_spellcast_vfx(commands: &mut Commands, pos: Vec3) {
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
pub(crate) fn advance_vfx(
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
pub(crate) struct FloatingText {
    timer: Timer,
}

pub(crate) fn spawn_floating_text(commands: &mut Commands, pos: Vec3, text: String, color: Color) {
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

pub(crate) fn advance_floaters(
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

pub(crate) struct BattleFxPlugin;

impl Plugin for BattleFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (sync_entities, update_reticle, advance_vfx, advance_floaters)
                .run_if(in_state(crate::AppState::Battle)),
        );
    }
}
