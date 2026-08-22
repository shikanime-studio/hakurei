//! Battle input: keyboard, mouse picking, touch routing, command senders.

use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use hakurei_core::world as core;
use hakurei_server::world::{ApplySpellcard, Command, EndTurn, Move};

use crate::camera::{GRID_H, GRID_W};
use crate::grid::{world_to_grid, GridHighlight};
use crate::net::{NetCommands, WorldProjection};
use crate::touch::TouchClicks;
use crate::SelectedCard;

// ---------- Input ----------

pub(crate) fn gcoord(c: &hakurei_server::world::Coord) -> core::Coord {
    core::Coord::new(c.x, c.y)
}

pub(crate) fn wcoord(c: core::Coord) -> hakurei_server::world::Coord {
    hakurei_server::world::Coord { x: c.x, y: c.y }
}

/// True when the entity is controlled by a human (not the server AI).
pub(crate) fn is_player(faction: u32) -> bool {
    faction != core::FACTION_MOUNTAIN
}

/// The active entity if it is player-controlled.
pub(crate) fn active_player(proj: &WorldProjection) -> Option<&hakurei_server::world::EntityState> {
    let entity = proj.entities.get(&proj.active_entity)?;
    is_player(entity.faction).then_some(entity)
}

/// Occupancy over the client projection (living entities only).
pub(crate) fn occupied(proj: &WorldProjection, cell: core::Coord) -> bool {
    proj.entities.values().any(|e| {
        e.alive
            && e.pos
                .as_ref()
                .is_some_and(|p| p.x == cell.x && p.y == cell.y)
    })
}

pub(crate) fn send_move(net: &NetCommands, actor: u32, path: Vec<core::Coord>) {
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

pub(crate) fn send_cast(net: &NetCommands, caster: u32, card_index: u32, target: core::Coord) {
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

pub(crate) fn handle_keyboard(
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

pub(crate) fn mouse_and_highlights(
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

pub(crate) struct BattleInputPlugin;

impl Plugin for BattleInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::AppState;
        app.add_systems(
            Update,
            handle_keyboard.run_if(in_state(AppState::Battle)),
        );
        app.add_systems(
            Update,
            crate::touch::touch_input
                .run_if(in_state(AppState::Battle))
                .before(mouse_and_highlights),
        );
        app.add_systems(
            Update,
            mouse_and_highlights.run_if(in_state(AppState::Battle)),
        );
    }
}
