//! gpui battle view (#432 — port of grid/camera/battle_fx, ADR-0008).
//!
//! The real-time board renders with gpui's retained 2D: grid cells as styled
//! divs, entities as markers inside their cell, driven by the authoritative
//! `ProjectionWorld` snapshots forwarded from the net task. (A raw wgpu
//! interop canvas was the ADR's first sketch; gpui 0.2's renderer is
//! blade-based, so retained 2D elements are the native path — the spike #426
//! and this port confirm no wgpu interop is needed.)

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};
use tokio::sync::mpsc;

use crate::net::{Command, ProjectionWorld};

/// Pixel size of one board cell.
const CELL: f32 = 44.0;

pub struct BattleScreen {
    pub world: Option<ProjectionWorld>,
    /// Outgoing commands (move / end turn).
    cmd_tx: mpsc::UnboundedSender<Command>,
    /// Battle reset ("Play Again").
    reset_tx: mpsc::UnboundedSender<()>,
    pub(crate) this: Option<WeakEntity<BattleScreen>>,
}

impl BattleScreen {
    pub fn new(
        cmd_tx: mpsc::UnboundedSender<Command>,
        reset_tx: mpsc::UnboundedSender<()>,
    ) -> Self {
        Self {
            world: None,
            cmd_tx,
            reset_tx,
            this: None,
        }
    }
}

fn faction_color(faction: u32) -> u32 {
    // Mirror of the old Bevy palette: player factions blue/green, mountain red.
    match faction {
        0 | 1 => 0x4488ff,
        _ => 0xcc4444,
    }
}

impl Render for BattleScreen {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(world) = &self.world else {
            return gpui::div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgb(0x191b1f))
                .text_color(gpui::rgb(0xf0f0f0))
                .child("Connecting to battle…")
                .into_any_element();
        };
        let mut by_pos: std::collections::HashMap<(i32, i32), &hakurei_client::world::EntityState> =
            std::collections::HashMap::new();
        for e in &world.entities {
            if e.alive {
                if let Some(pos) = &e.pos {
                    by_pos.insert((pos.x, pos.y), e);
                }
            }
        }
        let this = self.this.clone();
        let cmd_tx = self.cmd_tx.clone();
        let active = world.active_entity;
        let rows: Vec<gpui::AnyElement> = (0..world.height as i32)
            .map(|y| {
                let cells: Vec<gpui::AnyElement> = (0..world.width as i32)
                    .map(|x| {
                        let marker = by_pos.get(&(x, y));
                        let (bg, label) = match marker {
                            Some(e) => (
                                faction_color(e.faction),
                                format!("{} HP{}", e.id, e.hp),
                            ),
                            None => (0x23262b, String::new()),
                        };
                        // #433: click a cell to move the active entity there.
                        let this = this.clone();
                        let cmd_tx = cmd_tx.clone();
                        gpui::div()
                            .id((y * 4096 + x) as usize)
                            .w(gpui::px(CELL))
                            .h(gpui::px(CELL))
                            .border_1()
                            .border_color(gpui::rgb(0x3a3d42))
                            .bg(gpui::rgb(bg))
                            .cursor_pointer()
                            .child(
                                gpui::div()
                                    .text_xs()
                                    .text_color(gpui::rgb(0xf0f0f0))
                                    .child(label),
                            )
                            .on_click(move |_, _, cx| {
                                let cmd = Command::Move {
                                    actor: active,
                                    path: vec![hakurei_client::world::Coord { x, y }],
                                };
                                let _ = cmd_tx.send(cmd);
                                if let Some(this) = this.clone() {
                                    let _ = this.update(cx, |_, cx| cx.notify());
                                }
                            })
                            .into_any_element()
                    })
                    .collect();
                gpui::div().flex().flex_row().children(cells).into_any_element()
            })
            .collect();
        let status = match world.winner {
            Some(w) => format!("winner: entity {w}"),
            None => format!("tick {} — active entity {}", world.tick, world.active_entity),
        };
        // #433 HUD: active entity stats + End turn / Play again actions.
        // gpui exposes an accesskit tree for the window automatically.
        let active_stats = by_pos
            .values()
            .find(|e| e.id == world.active_entity)
            .map(|e| format!("entity {} — HP {} AP {} MP {}", e.id, e.hp, e.ap, e.mp))
            .unwrap_or_else(|| "no active entity".to_string());
        let this_end = self.this.clone();
        let this_again = self.this.clone();
        let cmd_tx = self.cmd_tx.clone();
        let reset_tx = self.reset_tx.clone();
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .bg(gpui::rgb(0x191b1f))
            .text_color(gpui::rgb(0xf0f0f0))
            .child(gpui::div().text_xl().child("Battle"))
            .child(gpui::div().text_sm().child(status))
            .child(gpui::div().flex().flex_col().children(rows))
            .child(gpui::div().text_sm().child(active_stats))
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        gpui::div()
                            .id("end-turn")
                            .px_4()
                            .py_2()
                            .border_1()
                            .border_color(gpui::rgb(0x888888))
                            .cursor_pointer()
                            .child("End turn")
                            .on_click(move |_, _, cx| {
                                let _ = cmd_tx.send(Command::EndTurn);
                                if let Some(this) = this_end.clone() {
                                    let _ = this.update(cx, |_, cx| cx.notify());
                                }
                            }),
                    )
                    .child(
                        gpui::div()
                            .id("play-again")
                            .px_4()
                            .py_2()
                            .border_1()
                            .border_color(gpui::rgb(0x888888))
                            .cursor_pointer()
                            .child("Play again")
                            .on_click(move |_, _, cx| {
                                let _ = reset_tx.send(());
                                if let Some(this) = this_again.clone() {
                                    let _ = this.update(cx, |_, cx| cx.notify());
                                }
                            }),
                    ),
            )
            .into_any_element()
    }
}
