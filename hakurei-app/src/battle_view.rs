//! gpui battle view (#432 — port of the old isometric board, #449 polish).
//!
//! The board renders with gpui retained 2D in the 2:1 dimetric projection
//! from docs/design/isometric-view.md: each cell is an absolutely positioned
//! tile (CC0 texture when present, flat color otherwise), with translucent
//! overlays for reachable cells / hover and a faction-colored marker + HP
//! label for entities. gpui 0.2's renderer is blade-based (no wgpu interop),
//! so retained 2D elements are the native path.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};
use tokio::sync::mpsc;

use crate::deck::{aoe_label, effect_label};
use crate::net::{Command, ProjectionWorld};
use hakurei_core::world::character::{spellcard_flavor, Spellcard};

/// Pixel size of one board cell (2:1 isometric diamond).
const TILE_W: f32 = 64.0;
const TILE_H: f32 = 32.0;

/// CC0 isometric forest tile (docs/design/asset-sources.md), 128x64, drawn
/// scaled to TILE_W x TILE_H. Falls back to a flat color when missing.
const TILE_PNG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/tile_forest.png");

pub struct BattleScreen {
    pub world: Option<ProjectionWorld>,
    /// The player's declared spellcards (hand), set when the class is picked.
    pub spellcards: Vec<Spellcard>,
    /// Armed hand card (click a card, then a board cell to cast).
    selected: Option<usize>,
    /// Story intro for the current zone's encounter (shown once per battle).
    pub intro: Option<String>,
    /// Scenario name behind the intro/epilogue.
    pub scenario: Option<String>,
    pub seen_intro: bool,
    /// Outgoing commands (move / cast / end turn).
    cmd_tx: mpsc::UnboundedSender<Command>,
    /// Battle reset ("Play Again").
    reset_tx: mpsc::UnboundedSender<()>,
    /// Currently hovered cell (drives the hover highlight).
    hover: Option<(i32, i32)>,
    pub(crate) this: Option<WeakEntity<BattleScreen>>,
}

impl BattleScreen {
    pub fn new(
        cmd_tx: mpsc::UnboundedSender<Command>,
        reset_tx: mpsc::UnboundedSender<()>,
    ) -> Self {
        Self {
            world: None,
            spellcards: Vec::new(),
            selected: None,
            intro: None,
            scenario: None,
            seen_intro: false,
            cmd_tx,
            reset_tx,
            hover: None,
            this: None,
        }
    }
}

fn faction_color(faction: u32) -> u32 {
    // Player factions blue, Youkai Mountain red.
    match faction {
        0 | 1 => 0x4488ff,
        _ => 0xcc4444,
    }
}

/// Chebyshev distance on the integer lattice (the sim's metric).
fn chebyshev(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// Cell center in board pixels for the 2:1 projection
/// (world_x = (gx - gy) * TILE_W/2, world_y = (gx + gy) * TILE_H/2).
fn cell_center(x: i32, y: i32, board_w: f32) -> (f32, f32) {
    let cx = (x - y) as f32 * (TILE_W / 2.0) + board_w / 2.0;
    let cy = (x + y) as f32 * (TILE_H / 2.0) + TILE_H / 2.0;
    (cx, cy)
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
        // Reachable cells for the active entity: Chebyshev distance ≤ MP,
        // in bounds, not blocked by another living entity.
        let active_pos = by_pos
            .values()
            .find(|e| e.id == world.active_entity)
            .and_then(|e| e.pos.clone());
        let active_mp = by_pos
            .values()
            .find(|e| e.id == world.active_entity)
            .map(|e| e.mp)
            .unwrap_or(0);
        let active_ap = by_pos
            .values()
            .find(|e| e.id == world.active_entity)
            .map(|e| e.ap)
            .unwrap_or(0);
        // Armed spellcard drives range (yellow) and AoE (orange) overlays.
        let armed_idx = self.selected.filter(|i| self.spellcards.get(*i).is_some());
        let armed = armed_idx.and_then(|i| self.spellcards.get(i));
        let bounds = (world.width as i32, world.height as i32);
        let mut range_cells: std::collections::HashSet<(i32, i32)> =
            std::collections::HashSet::new();
        if let (Some(card), Some(ap)) = (armed, active_pos) {
            for y in 0..bounds.1 {
                for x in 0..bounds.0 {
                    if chebyshev((x, y), (ap.x, ap.y)) <= card.range as i32 {
                        range_cells.insert((x, y));
                    }
                }
            }
        }
        let mut aoe_cells: std::collections::HashSet<(i32, i32)> =
            std::collections::HashSet::new();
        if let (Some(card), Some(h)) = (armed, self.hover) {
            for c in card.aoe.cells(
                hakurei_core::world::Coord { x: h.0, y: h.1 },
                bounds,
            ) {
                aoe_cells.insert((c.x, c.y));
            }
        }
        let mut reachable: std::collections::HashSet<(i32, i32)> =
            std::collections::HashSet::new();
        if let Some(ap) = active_pos {
            for y in 0..world.height as i32 {
                for x in 0..world.width as i32 {
                    let occupied = by_pos
                        .get(&(x, y))
                        .map(|e| e.id != world.active_entity)
                        .unwrap_or(false);
                    if !occupied && chebyshev((x, y), (ap.x, ap.y)) <= active_mp as i32 {
                        reachable.insert((x, y));
                    }
                }
            }
        }

        let this = self.this.clone();
        let cmd_tx = self.cmd_tx.clone();
        let active = world.active_entity;
        let hover = self.hover;
        let board_w = (world.width + world.height) as f32 * (TILE_W / 2.0);
        let board_h = (world.width + world.height) as f32 * (TILE_H / 2.0);
        let has_tile = std::path::Path::new(TILE_PNG).is_file();

        let cells: Vec<gpui::AnyElement> = (0..world.height as i32)
            .flat_map(|y| (0..world.width as i32).map(move |x| (x, y)))
            .map(|(x, y)| {
                let marker = by_pos.get(&(x, y));
                let (cx, cy) = cell_center(x, y, board_w);
                let is_reachable = reachable.contains(&(x, y));
                let is_hover = hover == Some((x, y));
                let is_aoe = aoe_cells.contains(&(x, y));
                let is_range = armed.is_some() && range_cells.contains(&(x, y));
                let this = this.clone();
                let cmd_tx = cmd_tx.clone();
                let this_hover = this.clone();
                let armed_idx = armed_idx;
                let mut cell = gpui::div()
                    .id((y * 4096 + x) as usize)
                    .absolute()
                    .left(gpui::px(cx - TILE_W / 2.0))
                    .top(gpui::px(cy - TILE_H / 2.0))
                    .w(gpui::px(TILE_W))
                    .h(gpui::px(TILE_H))
                    .cursor_pointer();
                // Base tile: texture when vendored, flat checker otherwise.
                if has_tile {
                    cell = cell.child(gpui::img(TILE_PNG).w(gpui::px(TILE_W)).h(gpui::px(TILE_H)));
                } else {
                    let base = if (x + y) % 2 == 0 { 0x2a4a2f } else { 0x23262b };
                    cell = cell.bg(gpui::rgb(base));
                }
                // AoE of the armed card (hot orange) / its range (Dofus red) /
                // move reachable (Dofus blue) / hover (white).
                if is_aoe {
                    cell = cell.child(
                        gpui::div()
                            .absolute()
                            .inset_0()
                            .bg(gpui::rgba(0xff5533cc)),
                    );
                } else if is_range {
                    cell = cell.child(
                        gpui::div()
                            .absolute()
                            .inset_0()
                            .bg(gpui::rgba(0xdd444488)),
                    );
                } else if is_reachable {
                    cell = cell.child(
                        gpui::div()
                            .absolute()
                            .inset_0()
                            .bg(gpui::rgba(0x4488ff55)),
                    );
                }
                if is_hover {
                    cell = cell.child(
                        gpui::div()
                            .absolute()
                            .inset_0()
                            .bg(gpui::rgba(0xffffff33))
                            .flex()
                            .items_end()
                            .justify_end()
                            .p_1()
                            .text_xs()
                            .text_color(gpui::rgb(0xffffff))
                            .child(format!("{x},{y}")),
                    );
                }
                // Entity marker: faction-colored disc + HP, AP/MP pips below.
                if let Some(e) = marker {
                    cell = cell.child(
                        gpui::div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .size_full()
                            .child(
                                gpui::div()
                                    .w(gpui::px(24.0))
                                    .h(gpui::px(24.0))
                                    .rounded_full()
                                    .bg(gpui::rgb(faction_color(e.faction)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .text_color(gpui::rgb(0xf0f0f0))
                                    .child(format!("{}", e.hp)),
                            )
                            .child(
                                gpui::div()
                                    .text_xs()
                                    .text_color(gpui::rgb(0xffd479))
                                    .child(format!("AP{} MP{}", e.ap, e.mp)),
                            ),
                    );
                }
                cell.on_mouse_move(move |_, _, cx| {
                    if let Some(this) = this_hover.clone() {
                        let _ = this.update(cx, |b, cx| {
                            b.hover = Some((x, y));
                            cx.notify();
                        });
                    }
                })
                .on_click(move |_, _, cx| {
                    // Armed card → cast at the cell; otherwise move there.
                    let cmd = match armed_idx {
                        Some(i) => Command::Cast {
                            caster: active,
                            card_index: i as u32,
                            target: hakurei_client::world::Coord { x, y },
                        },
                        None => Command::Move {
                            actor: active,
                            path: vec![hakurei_client::world::Coord { x, y }],
                        },
                    };
                    let _ = cmd_tx.send(cmd);
                    if let Some(this) = this.clone() {
                        let _ = this.update(cx, |b, cx| {
                            b.selected = None;
                            cx.notify();
                        });
                    }
                })
                .into_any_element()
            })
            .collect();

        let status = match world.winner {
            Some(w) => {
                // #304: postmortem offender + dominant idle cause (#298
                // line, lost with the Bevy HUD in the gpui migration).
                let offender = world
                    .entities
                    .iter()
                    .filter(|e| e.idle_ap_turns > 0)
                    .max_by_key(|e| e.idle_ap_turns)
                    .map(|e| {
                        format!(
                            " — worst: entity {} ({} turns, mostly {})",
                            e.id,
                            e.idle_ap_turns,
                            if e.idle_ap_banked_turns > e.idle_ap_starved_turns {
                                "banked"
                            } else {
                                "starved"
                            }
                        )
                    })
                    .unwrap_or_default();
                let epilogue = self
                    .scenario
                    .as_deref()
                    .and_then(hakurei_content::scenarios::scenario_story)
                    .map(|(_, epi)| epi)
                    .unwrap_or("The battle is over.");
                let won = by_pos
                    .values()
                    .find(|e| e.id == w)
                    .map(|e| e.faction)
                    .map(|f| f == 0 || f == 1)
                    .unwrap_or(false);
                format!("{} — {epilogue}{offender}", if won { "Victory" } else { "Defeat" })
            }
)
            None => format!("tick {} — active entity {}", world.tick, world.active_entity),
        };
        // Turn-order timeline (Dofus-style strip): alive entities, active one
        // highlighted.
        let timeline: Vec<gpui::AnyElement> = world
            .entities
            .iter()
            .filter(|e| e.alive)
            .map(|e| {
                let is_active = e.id == world.active_entity;
                gpui::div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .mr_2()
                    .px_2()
                    .py_1()
                    .border_1()
                    .rounded_md()
                    .border_color(if is_active {
                        gpui::rgb(0xffd479)
                    } else {
                        gpui::rgb(0x444444)
                    })
                    .bg(if is_active {
                        gpui::rgb(0x2a2a30)
                    } else {
                        gpui::rgb(0x1d2026)
                    })
                    .child(
                        gpui::div()
                            .w(gpui::px(10.0))
                            .h(gpui::px(10.0))
                            .rounded_full()
                            .bg(gpui::rgb(faction_color(e.faction))),
                    )
                    .child(
                        gpui::div()
                            .text_xs()
                            .text_color(gpui::rgb(0xf0f0f0))
                            .child(format!("#{id} HP{hp}", id = e.id, hp = e.hp)),
                    )
                    .into_any_element()
            })
            .collect();
        // #433 HUD: active entity stats + End turn / Play again actions.
        // gpui exposes an accesskit tree for the window automatically.
        let active_stats = by_pos
            .values()
            .find(|e| e.id == world.active_entity)
            .map(|e| format!("entity {} — HP {} AP {} MP {}", e.id, e.hp, e.ap, e.mp))
            .unwrap_or_else(|| "no active entity".to_string());
        // Hand: click a card to arm it, then click a board cell to cast.
        let this_hand = self.this.clone();
        let hand: Vec<gpui::AnyElement> = self
            .spellcards
            .iter()
            .enumerate()
            .map(|(i, card)| {
                let this = this_hand.clone();
                let affordable = card.ap_cost <= active_ap;
                let is_sel = self.selected == Some(i);
                let ap_cost = card.ap_cost;
                let (desc, quote) = spellcard_flavor(card.name).unwrap_or(("", ""));
                gpui::div()
                    .id(i)
                    .w(gpui::px(170.0))
                    .p_2()
                    .border_1()
                    .rounded_md()
                    .border_color(if is_sel {
                        gpui::rgb(0xffd479)
                    } else {
                        gpui::rgb(0x666666)
                    })
                    .bg(if is_sel {
                        gpui::rgb(0x3a3320)
                    } else {
                        gpui::rgb(0x1d2026)
                    })
                    .opacity(if affordable { 1.0 } else { 0.45 })
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        gpui::div()
                            .text_xs()
                            .text_color(gpui::rgb(0xf0f0f0))
                            .child(card.name),
                    )
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .text_xs()
                            .text_color(gpui::rgb(0xffd479))
                            .child(format!("{} AP", card.ap_cost))
                            .child(
                                gpui::div()
                                    .text_color(gpui::rgb(0xa8c7a8))
                                    .child(format!("r{} · {}", card.range, aoe_label(&card.aoe))),
                            ),
                    )
                    .child(
                        gpui::div()
                            .text_xs()
                            .text_color(gpui::rgb(0xd8d8d8))
                            .child(format!("{}: {}", effect_label(&card.effect), desc)),
                    )
                    .child(
                        gpui::div()
                            .text_xs()
                            .italic()
                            .text_color(gpui::rgb(0x8a8f98))
                            .child(format!("“{quote}”")),
                    )
                    .on_click(move |_, _, cx| {
                        if let Some(this) = this.clone() {
                            let _ = this.update(cx, move |b, cx| {
                                if b.selected == Some(i) {
                                    b.selected = None;
                                } else if ap_cost <= active_ap {
                                    b.selected = Some(i);
                                }
                                cx.notify();
                            });
                        }
                    })
                    .into_any_element()
            })
            .collect();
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
            .child(
                gpui::div()
                    .text_xs()
                    .text_color(gpui::rgb(0x8a8f98))
                    .child("Move: click a blue cell · Cast: click a card in your hand, then a red cell · Then “End turn”"),
            )
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .children(timeline),
            )
            .child(gpui::div().text_sm().child(status))
            .child(
                gpui::div()
                    .relative()
                    .w(gpui::px(board_w))
                    .h(gpui::px(board_h))
                    .children(cells),
            )
            .child(gpui::div().text_sm().child(active_stats))
            .child(
                gpui::div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(gpui::div().text_xs().text_color(gpui::rgb(0x8a8f98)).child(
                        "Hand — click a card to arm it, then a board cell to cast (or move)",
                    ))
                    .child(gpui::div().flex().flex_row().flex_wrap().gap_2().children(hand)),
            )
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
            .child(if !self.seen_intro {
                if let Some(intro) = &self.intro {
                    let this = self.this.clone();
                    gpui::div()
                        .absolute()
                        .inset_0()
                        .bg(gpui::rgba(0x000000cc))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            gpui::div()
                                .w(gpui::px(520.0))
                                .p_6()
                                .border_1()
                                .border_color(gpui::rgb(0xcc4444))
                                .rounded_lg()
                                .bg(gpui::rgb(0x1d2026))
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(
                                    gpui::div()
                                        .text_lg()
                                        .text_color(gpui::rgb(0xe8e0d0))
                                        .child(intro.clone()),
                                )
                                .child(
                                    gpui::div()
                                        .id("intro-fight")
                                        .px_4()
                                        .py_2()
                                        .border_1()
                                        .border_color(gpui::rgb(0xcc4444))
                                        .cursor_pointer()
                                        .child("Fight")
                                        .on_click(move |_, _, cx| {
                                            if let Some(this) = this.clone() {
                                                let _ = this.update(cx, |b, cx| {
                                                    b.seen_intro = true;
                                                    cx.notify();
                                                });
                                            }
                                        }),
                                ),
                        )
                        .into_any_element()
                } else {
                    gpui::div().into_any_element()
                }
            } else {
                gpui::div().into_any_element()
            })
            .into_any_element()
    }
}
