//! The look shared by every screen: ink-dark night, washi paper and vermilion,
//! with colour saved for danmaku. Direction: docs/design/art-direction.md.

use std::borrow::Cow;

use gpui::{
    App, Div, ElementId, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, px, rgb, rgba,
};
use hakurei_core::world::character::SpellEffect;

use crate::content;

/// Serif for names, titles and spell cards. Holds only the kanji the client
/// shows; docs/design/asset-sources.md says how to add more.
pub const DISPLAY: &str = "Shippori Mincho";
/// Sans serif for everything that is read rather than looked at.
pub const BODY: &str = "Zen Kaku Gothic New";

/// Night behind everything, and the panels laid over it.
pub const NIGHT: u32 = 0x14122a;
pub const PANEL: u32 = 0x211d3d;
pub const LINE: u32 = 0x4a4470;
/// Text on the night.
pub const TEXT: u32 = 0xf6eedf;
pub const MUTED: u32 = 0xb9b0cc;
/// Paper, and ink on paper.
pub const PAPER: u32 = 0xf4ead6;
pub const PAPER_EDGE: u32 = 0xd3bf98;
pub const SUMI: u32 = 0x2a2230;
pub const SUMI_SOFT: u32 = 0x65545a;
/// The main action, and nothing else that can be clicked.
pub const VERMILION: u32 = 0xc5342f;
/// Whose turn it is, and what is selected.
pub const GOLD: u32 = 0xf4c95d;
/// Sides of a battle.
pub const ALLY: u32 = 0x69aef5;
pub const FOE: u32 = 0xe8575a;
/// What somebody asks of the player.
pub const ERRAND: u32 = 0x7fce8f;

const FAN_WORK: &str = "Unofficial fan work based on Touhou Project by ZUN / Team Shanghai Alice";

/// Register the game's fonts. Call once, before the first window opens.
pub fn init(cx: &App) {
    let fonts = [
        "ShipporiMincho-SemiBold",
        "ZenKakuGothicNew-Regular",
        "ZenKakuGothicNew-Bold",
    ]
    .into_iter()
    .filter_map(|name| content::read(&format!("fonts/{name}.ttf")))
    .map(|(_, font)| Cow::Borrowed(font))
    .collect();
    // Without them gpui falls back to system fonts, which still reads fine.
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("fonts not loaded: {e}");
    }
}

/// Text in the display serif.
pub fn title(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(DISPLAY)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(text.into())
}

/// The one action a screen is about.
pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .px_8()
        .py_2()
        .rounded_sm()
        .bg(rgb(VERMILION))
        .hover(|s| s.bg(rgb(0xdb4840)))
        .active(|s| s.bg(rgb(0xa3282a)))
        .text_color(rgb(0xffffff))
        .text_center()
        .cursor_pointer()
        .child(title(label))
}

/// The main action while it can't be used.
pub fn primary_disabled(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .px_8()
        .py_2()
        .rounded_sm()
        .bg(rgb(PANEL))
        .text_color(rgb(MUTED))
        .text_center()
        .child(title(label))
}

/// An action next to the main one.
pub fn secondary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .px_4()
        .py_2()
        .rounded_sm()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .hover(|s| s.border_color(rgb(GOLD)))
        .text_color(rgb(TEXT))
        .text_center()
        .cursor_pointer()
        .child(title(label))
}

/// A sheet of paper with a vermilion band along its top.
pub fn paper() -> Div {
    div()
        .bg(rgb(PAPER))
        .text_color(rgb(SUMI))
        .border_1()
        .border_color(rgb(PAPER_EDGE))
        .border_t_4()
        .rounded_sm()
        .shadow_lg()
}

/// A panel of the interface that stays on screen while the player looks past it.
pub fn night() -> Div {
    div()
        .rounded_sm()
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgba(NIGHT << 8 | 0xee))
        .text_color(rgb(TEXT))
}

/// The frame of a window: its title, a button that closes it, and room for the
/// content.
pub fn window(name: impl Into<SharedString>, close: Stateful<Div>) -> Div {
    night()
        .bg(rgba(NIGHT << 8 | 0xf4))
        .border_t_4()
        .border_color(rgb(VERMILION))
        .occlude()
        .shadow_lg()
        .p_5()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(title(name).text_2xl())
                .child(close),
        )
}

/// One of several things to pick from, of which one is chosen.
pub fn choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_sm()
        .border_1()
        .border_color(rgb(if chosen { GOLD } else { LINE }))
        .text_sm()
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(GOLD)))
        .child(label.into())
}

/// The key that does the same as the button it sits on.
pub fn keycap(key: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .px(px(6.0))
        .rounded_xs()
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(NIGHT))
        .text_color(rgb(MUTED))
        .text_size(px(11.0))
        .line_height(px(16.0))
        .font_weight(gpui::FontWeight::BOLD)
        .child(key.into())
}

/// What a card costs: its action points in a vermilion disc.
pub fn cost(ap: u32) -> Div {
    div()
        .flex_none()
        .size(px(26.0))
        .rounded_full()
        .bg(rgb(VERMILION))
        .text_color(rgb(0xffffff))
        .text_sm()
        .font_weight(gpui::FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(ap.to_string())
}

/// Darkens a backdrop from one side (0 = top, 90 = right) so text reads on it.
pub fn shade(angle: f32, near: u32, far: u32) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(linear_gradient(
            angle,
            linear_color_stop(rgba(NIGHT << 8 | far), 0.0),
            linear_color_stop(rgba(NIGHT << 8 | near), 1.0),
        ))
}

/// The note every fan work has to carry.
pub fn fan_work_note() -> Div {
    div().text_xs().text_color(rgb(MUTED)).child(FAN_WORK)
}

/// One kanji that names what a card does, stamped on its corner.
fn effect_seal(effect: &SpellEffect) -> &'static str {
    match effect {
        SpellEffect::Damage(_) => "弾",
        SpellEffect::Freeze => "氷",
        SpellEffect::Drain(_) => "吸",
        SpellEffect::Push(_) => "突",
        SpellEffect::Pull(_) => "寄",
        SpellEffect::Glyph { .. } => "結",
    }
}

/// The frame of a spell card: a paper talisman with its cost in a vermilion
/// disc and the effect's seal in the caster's colour. Callers add the text.
pub fn spell_card(
    id: impl Into<ElementId>,
    name: &str,
    ap_cost: u32,
    effect: &SpellEffect,
    caster: u32,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .p_3()
        .flex()
        .flex_col()
        .gap_1()
        .rounded_sm()
        .bg(rgb(if selected { 0xfffaea } else { PAPER }))
        .text_color(rgb(SUMI))
        .border_2()
        .border_color(rgb(if selected { GOLD } else { PAPER_EDGE }))
        .hover(|s| s.border_color(rgb(GOLD)))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(cost(ap_cost))
                .child(
                    title(name.to_string())
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .line_height(px(18.0)),
                ),
        )
        .child(
            div()
                .absolute()
                .bottom_2()
                .right_2()
                .size(px(26.0))
                .rounded_xs()
                .bg(rgb(caster))
                .text_color(rgb(0xffffff))
                .flex()
                .items_center()
                .justify_center()
                .child(title(effect_seal(effect))),
        )
}
