//! The look shared by every screen: ink-dark night, washi paper and vermilion,
//! with colour saved for danmaku. Direction: docs/design/art-direction.md.

use std::borrow::Cow;

use gpui::{
    App, Div, ElementId, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, px, rgb, rgba,
};
use hakurei_core::world::character::SpellEffect;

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

const FAN_WORK: &str = "Unofficial fan work based on Touhou Project by ZUN / Team Shanghai Alice";

/// Register the embedded fonts. Call once, before the first window opens.
pub fn init(cx: &App) {
    let fonts: [&'static [u8]; 3] = [
        include_bytes!("../assets/fonts/ShipporiMincho-SemiBold.ttf"),
        include_bytes!("../assets/fonts/ZenKakuGothicNew-Regular.ttf"),
        include_bytes!("../assets/fonts/ZenKakuGothicNew-Bold.ttf"),
    ];
    // Without them gpui falls back to system fonts, which still reads fine.
    if let Err(e) = cx
        .text_system()
        .add_fonts(fonts.map(Cow::Borrowed).to_vec())
    {
        eprintln!("embedded fonts not loaded: {e}");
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

/// Ground of a zone's battlefield: two tile tones and the side of the
/// terrace. Tiles stay clear of saturated red and blue,
/// which mark where a spell reaches and where a character can walk.
#[derive(Debug, Clone, Copy)]
pub struct Ground {
    pub tiles: [u32; 2],
    pub side: u32,
}

pub fn ground(zone: &str) -> Ground {
    let (a, b, side) = match zone {
        "hakurei_shrine" => (0x9a8a78, 0x8d7d6e, 0x4a3b4a),
        "human_village" => (0xa8946a, 0x9c8860, 0x554634),
        "misty_lake" => (0xc3d3d6, 0xb4c7cc, 0x54728a),
        "scarlet_devil_mansion" => (0x91859a, 0x82768c, 0x3a1626),
        "youkai_mountain" => (0x9a9270, 0x8c8464, 0x4b2c28),
        "bamboo_forest" => (0x5d8560, 0x527957, 0x1f3d38),
        "netherworld" => (0xc4c0dc, 0xb5b0d0, 0x5b5784),
        "former_hell" => (0x5f5460, 0x534854, 0x1f0d13),
        "muenzuka" => (0x7d6268, 0x70565e, 0x33222e),
        _ => (0x55835a, 0x4a7751, 0x1f3a35),
    };
    Ground {
        tiles: [a, b],
        side,
    }
}
