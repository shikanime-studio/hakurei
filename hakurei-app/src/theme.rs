//! The look shared by every screen, and by the website: daylight on the places
//! of the game, white panels with a corner cut off, and the red of the shrine.
//! In the dark theme it is evening in the same places. Direction:
//! docs/design/art-direction.md. What the colours and sizes have to meet:
//! docs/design/accessibility.md.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use gpui::{
    App, Bounds, Div, ElementId, InteractiveElement, IntoElement, ParentElement, PathBuilder,
    Pixels, Rems, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement,
    StrikethroughStyle, Styled, Text, Window, canvas, div, linear_color_stop, linear_gradient,
    point, px, rems, rgb, rgba,
};
use hakurei_core::world::character::SpellEffect;

use crate::content;

/// Heavy brush-like serif for names, titles and spell cards. Holds only the
/// kanji the client shows; docs/design/asset-sources.md says how to add more.
pub const DISPLAY: &str = "Kaisei Tokumin";
/// Sans serif for everything that is read rather than looked at.
pub const BODY: &str = "Inter";

/// The colours of one theme.
struct Colors {
    /// Behind everything, and a lighter field on it.
    page: u32,
    mist: u32,
    /// Panels, and the keys on them.
    sheet: u32,
    /// Between things. It is too faint to be the only edge of a control.
    line: u32,
    /// The edge of a control.
    edge: u32,
    ink: u32,
    soft: u32,
    /// The two sides of a battle, and what somebody asks of the player.
    ally: u32,
    foe: u32,
    errand: u32,
    /// A declared card, which the player has to react to.
    sign: u32,
}

const LIGHT: Colors = Colors {
    page: 0xf7fafc,
    mist: 0xe4eef5,
    sheet: 0xffffff,
    line: 0xb9c7d3,
    edge: 0x6b7d90,
    ink: 0x1c2a3c,
    soft: 0x4b5a6c,
    ally: 0x1b4f9c,
    foe: 0xa3202b,
    errand: 0x22622f,
    sign: 0xa30f62,
};

const DARK: Colors = Colors {
    page: 0x121b29,
    mist: 0x1a2738,
    sheet: 0x22324a,
    line: 0x40546f,
    edge: 0x8ca0ba,
    ink: 0xeef4fa,
    soft: 0xb4c3d3,
    ally: 0xa5c9ff,
    foe: 0xff9d95,
    errand: 0x9fdcab,
    sign: 0xffa6da,
};

/// The accent of each region, by day and in the evening.
const ACCENTS: &[(&str, u32, u32)] = &[
    ("hakurei_shrine", 0xa3202b, 0xff9d95),
    ("human_village", 0x6b5010, 0xecd084),
    ("forest_of_magic", 0x2a5c33, 0xa6dba9),
    ("misty_lake", 0x1b4f9c, 0xa5c9ff),
    ("scarlet_devil_mansion", 0x8c1f45, 0xffa8c4),
    ("youkai_mountain", 0x8a3d10, 0xffb78c),
    ("bamboo_forest", 0x41590f, 0xc5de93),
    ("netherworld", 0x7a2f72, 0xf0b8e8),
    ("former_hell", 0x94300f, 0xffb093),
    ("muenzuka", 0x99243c, 0xffa6b2),
];

/// The red of the shrine, which only the main action has as its ground.
pub const RED: u32 = 0xa3202b;
const RED_DEEP: u32 = 0x7c141e;
/// Marks on the land and on maps, where light and dark are not known.
pub const GOLD: u32 = 0xf3c14b;
/// Behind light text that lies on the land in both themes.
pub const NIGHT: u32 = 0x121b29;
/// What an announced card marks.
pub const SIGN: u32 = 0xb80f6e;

const FAN_WORK: &str = "Unofficial fan work based on Touhou Project by ZUN / Team Shanghai Alice";

static EVENING: AtomicBool = AtomicBool::new(false);
static PLACE: AtomicUsize = AtomicUsize::new(0);

/// Whether the dark theme is on.
pub fn is_dark() -> bool {
    EVENING.load(Relaxed)
}

/// Choose the theme. Returns whether that changed anything.
pub fn set_dark(dark: bool) -> bool {
    EVENING.swap(dark, Relaxed) != dark
}

/// Take the accent of the region the player is in.
pub fn set_place(region: &str) {
    let at = ACCENTS.iter().position(|(name, ..)| *name == region);
    PLACE.store(at.unwrap_or(0), Relaxed);
}

fn colors() -> &'static Colors {
    if is_dark() { &DARK } else { &LIGHT }
}

pub fn page() -> u32 {
    colors().page
}

pub fn mist() -> u32 {
    colors().mist
}

pub fn sheet() -> u32 {
    colors().sheet
}

pub fn line() -> u32 {
    colors().line
}

pub fn edge() -> u32 {
    colors().edge
}

pub fn ink() -> u32 {
    colors().ink
}

pub fn soft() -> u32 {
    colors().soft
}

pub fn ally() -> u32 {
    colors().ally
}

pub fn foe() -> u32 {
    colors().foe
}

pub fn errand() -> u32 {
    colors().errand
}

/// What somebody whispers, and what the guild says.
pub fn whisper() -> u32 {
    if is_dark() { 0xf0b8e8 } else { 0x7a2f72 }
}

pub fn guild() -> u32 {
    if is_dark() { 0xffb78c } else { 0x8a3d10 }
}

pub fn sign() -> u32 {
    colors().sign
}

/// What is chosen or important, in the colour of the region.
pub fn accent() -> u32 {
    let (_, day, evening) = ACCENTS[PLACE.load(Relaxed)];
    if is_dark() { evening } else { day }
}

/// A length that grows with the text size the player chose: `n` pixels when it
/// is normal.
pub fn u(n: f32) -> Rems {
    rems(n / 16.0)
}

static SCALE: AtomicUsize = AtomicUsize::new(100);

/// Take the text size the player chose: pixels in a rem.
pub fn set_rem(rem: f32) {
    SCALE.store((rem / 16.0 * 100.0).round() as usize, Relaxed);
}

/// Whether the text is so large that the screens have to leave something out.
pub fn is_large() -> bool {
    SCALE.load(Relaxed) >= 130
}

static ROOM: AtomicUsize = AtomicUsize::new(1280);

/// Take how wide the window is, in pixels.
pub fn set_room(wide: f32) {
    ROOM.store(wide as usize, Relaxed);
}

/// As `u`, for the content of a window, which is never wider than the screen.
pub fn wide(n: f32) -> Pixels {
    px(scaled(n).min(ROOM.load(Relaxed) as f32 - 80.0))
}

thread_local! {
    /// What scrolls on the screen, and in the window over it.
    static SCROLLS: [ScrollHandle; 2] = [ScrollHandle::new(), ScrollHandle::new()];
    static OVER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Take whether a window lies over the screen, and begin at its top.
pub fn set_over(over: bool) {
    OVER.set(over);
    SCROLLS.with(|scrolls| scrolls[1].set_offset(Default::default()));
}

/// What the keyboard scrolls now.
fn scroll() -> ScrollHandle {
    SCROLLS.with(|scrolls| scrolls[usize::from(OVER.get())].clone())
}

/// Scroll by some pages. Returns whether there is anything to scroll.
pub fn scroll_by(pages: f32) -> bool {
    let scroll = scroll();
    let most = scroll.max_offset().y;
    if most <= px(0.0) {
        return false;
    }
    let mut at = scroll.offset();
    at.y = (at.y - scroll.bounds().size.height * pages).clamp(-most, px(0.0));
    scroll.set_offset(at);
    true
}

/// Brings what has the focus into view, as gpui does not. A child can't ask
/// whether its parent has the focus, so the parent's style tells it: with a line
/// through its text that is not painted.
fn follow_focus() -> impl IntoElement {
    let follow = |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
        let marked = window.text_style().strikethrough;
        if marked.is_none_or(|line| line.thickness > px(0.0)) || !window.last_input_was_keyboard() {
            return;
        }
        let scroll = scroll();
        let (room, most) = (scroll.bounds(), scroll.max_offset().y);
        let above = room.top() - bounds.top();
        let below = bounds.bottom() - room.bottom();
        let by = if above > px(0.5) {
            above + px(8.0)
        } else if below > px(0.5) {
            -below - px(8.0)
        } else {
            return;
        };
        let mut at = scroll.offset();
        let to = (at.y + by).clamp(-most, px(0.0));
        if to != at.y {
            at.y = to;
            scroll.set_offset(at);
            window.refresh();
        }
    };
    canvas(follow, |_, (), _, _| ()).absolute().size_full()
}

/// As `u`, for what is placed by counting pixels.
pub fn scaled(n: f32) -> f32 {
    n * SCALE.load(Relaxed) as f32 / 100.0
}

/// Register the game's fonts. Call once, before the first window opens.
pub fn init(cx: &App) {
    let fonts = [
        "KaiseiTokumin-ExtraBold",
        "Inter-Regular",
        "Inter-Bold",
        // For the names and the words of players who write Japanese.
        "ZenKakuGothicNew-Regular",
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

/// The same for a control, whose label a screen reader reads already.
pub fn named(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(DISPLAY)
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .child(text.into())
}

/// Text in the display serif.
pub fn title(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(DISPLAY)
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .child(words(text))
}

/// Text that a screen reader reads, too. What is not a control and has no label
/// needs it.
pub fn words(text: impl Into<SharedString>) -> Text {
    let text = text.into();
    Text::new(ElementId::Name(text.clone()), text)
}

/// The outline of a panel without its lower right corner.
fn cut_path(mut path: PathBuilder, b: Bounds<Pixels>, across: Pixels, up: Pixels) -> PathBuilder {
    path.move_to(b.origin);
    path.line_to(b.top_right());
    path.line_to(point(b.right(), b.bottom() - up));
    path.line_to(point(b.right() - across, b.bottom()));
    path.line_to(b.bottom_left());
    path.close();
    path
}

/// How a surface is painted: its ground with transparency, its edge, and the
/// colour of the band along its top.
#[derive(Clone, Copy)]
struct Surface {
    ground: u32,
    edge: Option<(u32, f32)>,
    band: Option<u32>,
    raised: bool,
    /// Wide and high, in rem.
    cut: (f32, f32),
}

impl Surface {
    /// Lies behind the content of its parent, `inset` pixels within its border.
    fn behind(self, inset: f32) -> Div {
        let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let rem = f32::from(window.rem_size());
            let most = f32::from(bounds.size.height.min(bounds.size.width)) * 0.4;
            let (across, up) = (
                px((self.cut.0 * rem).min(most)),
                px((self.cut.1 * rem).min(most)),
            );
            if self.raised {
                let mut below = bounds;
                below.origin += point(px(0.0), px(5.0));
                if let Ok(path) = cut_path(PathBuilder::fill(), below, across, up).build() {
                    window.paint_path(path, rgba(0x0c16_242e));
                }
            }
            if let Ok(path) = cut_path(PathBuilder::fill(), bounds, across, up).build() {
                window.paint_path(path, rgba(self.ground));
            }
            if let Some((color, wide)) = self.edge {
                let within = bounds.inset(px(wide / 2.0));
                let path = cut_path(PathBuilder::stroke(px(wide)), within, across, up);
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(color));
                }
            }
            if let Some(color) = self.band {
                let mut band = bounds;
                band.size.height = px(4.0);
                window.paint_quad(gpui::fill(band, rgb(color)));
            }
        };
        div()
            .absolute()
            .top(px(inset))
            .bottom(px(inset))
            .left(px(inset))
            .right(px(inset))
            .child(canvas(|_, _, _| (), paint).size_full())
    }
}

/// How far the ring of the focus lies from what it surrounds.
const RING: f32 = 3.0;

/// Something to press that the keyboard reaches as well. Its ring shows only
/// while the keyboard is used.
pub fn control(
    id: impl Into<ElementId>,
    role: Role,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    pressable(div().id(id), role, label)
}

/// Makes something that is there already a control.
pub fn pressable(
    element: Stateful<Div>,
    role: Role,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    element
        .group("key")
        .role(role)
        .aria_label(label)
        .tab_index(0)
        .border(px(RING))
        .border_color(gpui::transparent_black())
        .focus_visible(|s| {
            let mut s = s.border_color(rgb(accent()));
            s.text.strikethrough = Some(StrikethroughStyle::default());
            s
        })
        .cursor_pointer()
        .child(follow_focus())
}

/// A line of a list or a menu to press.
pub fn row(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    control(id, Role::Button, label).hover(|s| s.bg(rgb(mist())))
}

/// A flat key with a cut corner. `hover` is its ground under the mouse.
fn key(
    id: impl Into<ElementId>,
    label: SharedString,
    ground: u32,
    hover: u32,
    edge: Option<(u32, f32)>,
) -> Stateful<Div> {
    let face = |ground: u32| Surface {
        ground: ground << 8 | 0xff,
        edge,
        band: None,
        raised: false,
        cut: (0.8, 0.62),
    };
    control(id, Role::Button, label.clone())
        .relative()
        .text_center()
        .child(face(ground).behind(1.0))
        .child(
            face(hover)
                .behind(1.0)
                .invisible()
                .group_hover("key", |s| s.visible()),
        )
        .child(named(label).relative())
}

/// The one action a screen is about.
pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    key(id, label.into(), RED, RED_DEEP, None)
        .px_8()
        .py_2()
        .text_color(rgb(0xffffff))
}

/// The main action while it can't be used.
pub fn primary_disabled(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    let ground = if is_dark() { 0x34465c } else { 0xd5dfe7 };
    key(id, label.into(), ground, ground, None)
        .tab_stop(false)
        .aria_description("Not possible now")
        .px_8()
        .py_2()
        .text_color(rgb(soft()))
        .cursor_default()
}

/// An action next to the main one.
pub fn secondary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    key(id, label.into(), sheet(), mist(), Some((edge(), 1.5)))
        .px_4()
        .py_2()
        .text_color(rgb(ink()))
}

/// Whether a control is on. Radio buttons and buttons tell a screen reader this
/// way: `aria_selected` is for the rows of a list, and Windows drops it here.
pub fn toggled(on: bool) -> gpui::Toggled {
    match on {
        true => gpui::Toggled::True,
        false => gpui::Toggled::False,
    }
}

/// One of several things to pick from, of which one is chosen.
pub fn choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: bool,
) -> Stateful<Div> {
    let (ground, hover, edge) = match chosen {
        true => (accent(), accent(), None),
        false => (sheet(), mist(), Some((edge(), 1.5))),
    };
    key(id, label.into(), ground, hover, edge)
        .role(Role::RadioButton)
        .aria_toggled(toggled(chosen))
        .px_3()
        .py_1()
        .text_sm()
        .text_color(rgb(if chosen { sheet() } else { ink() }))
}

/// A white panel with a band in this colour along its top.
pub fn panel_of(color: u32) -> Div {
    let surface = Surface {
        ground: sheet() << 8 | 0xff,
        edge: None,
        band: Some(color),
        raised: true,
        cut: (1.4, 1.4),
    };
    div()
        .relative()
        .text_color(rgb(ink()))
        .child(surface.behind(0.0))
}

/// A white panel with the accent of the region.
pub fn panel() -> Div {
    panel_of(accent())
}

/// A panel of the interface that stays on screen while the player looks past it.
pub fn quiet() -> Div {
    let surface = Surface {
        ground: sheet() << 8 | 0xf2,
        edge: Some((line(), 1.0)),
        band: None,
        raised: false,
        cut: (0.9, 0.9),
    };
    div()
        .relative()
        .text_color(rgb(ink()))
        .child(surface.behind(0.0))
}

/// A quiet panel that wants something, with its colour on the left.
pub fn note_of(color: u32) -> Div {
    quiet().child(
        div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(px(4.0))
            .bg(rgb(color)),
    )
}

/// The frame of a window: its title, a button that closes it, and its content,
/// which scrolls where `room` is too small for it.
pub fn window(
    name: impl Into<SharedString>,
    close: Stateful<Div>,
    content: gpui::AnyElement,
    room: gpui::Size<Pixels>,
) -> Div {
    panel()
        .occlude()
        .max_w(room.width - px(32.0))
        .max_h(room.height - px(32.0))
        .p_5()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .child(title(name).text_2xl())
                .child(close),
        )
        .child(
            div()
                .id("window-content")
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&SCROLLS.with(|scrolls| scrolls[1].clone()))
                .child(content),
        )
}

/// The key that does the same as the button it sits on.
pub fn keycap(key: impl Into<SharedString>) -> Div {
    div()
        .relative()
        .flex_none()
        .px(u(6.0))
        .rounded_xs()
        .border_1()
        .border_color(rgb(edge()))
        .bg(rgb(page()))
        .text_color(rgb(soft()))
        .text_size(u(11.0))
        .line_height(u(16.0))
        .font_weight(gpui::FontWeight::BOLD)
        .child(key.into())
}

/// What a card costs: its action points in a red disc.
pub fn cost(ap: u32) -> Div {
    div()
        .flex_none()
        .size(u(26.0))
        .rounded_full()
        .bg(rgb(RED))
        .text_color(rgb(0xffffff))
        .text_sm()
        .font_weight(gpui::FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(ap.to_string())
}

/// How much there is of something, as a part of 1.
pub fn bar(part: f32, color: u32) -> Div {
    div()
        .w_full()
        .h(u(8.0))
        .border_1()
        .border_color(rgb(edge()))
        .bg(rgb(mist()))
        .child(
            div()
                .h_full()
                .w(gpui::relative(part.clamp(0.0, 1.0)))
                .bg(rgb(color)),
        )
}

/// A mark on a map or beside a name. Its shape says as much as its colour.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Disc,
    Square,
    Diamond,
    Triangle,
}

/// A mark `size` pixels wide, with an edge that shows it on any ground.
pub fn mark(mark: Mark, color: u32, size: f32) -> Div {
    let corners: Vec<(f32, f32)> = match mark {
        Mark::Disc => (0..16)
            .map(|i| (i as f32 * std::f32::consts::TAU / 16.0).sin_cos())
            .collect(),
        Mark::Square => vec![(-0.75, -0.75), (0.75, -0.75), (0.75, 0.75), (-0.75, 0.75)],
        Mark::Diamond => vec![(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)],
        Mark::Triangle => vec![(0.0, -0.95), (1.0, 0.8), (-1.0, 0.8)],
    };
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let middle = bounds.center();
        for (reach, color) in [(0.5, NIGHT), (0.42, 0xffffff), (0.32, color)] {
            let reach = bounds.size.width * reach;
            let at = |(x, y): &(f32, f32)| middle + point(reach * *x, reach * *y);
            let points: Vec<_> = corners.iter().map(at).collect();
            let mut path = PathBuilder::fill();
            path.add_polygon(&points, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(color));
            }
        }
    };
    div()
        .flex_none()
        .size(px(size))
        .child(canvas(|_, _, _| (), paint).size_full())
}

/// Lays paper over a backdrop and leaves a round window in it, with a white ring
/// and a thin one around that. `middle` and `radius` are parts of the height and
/// the width.
pub fn round_window(middle: (f32, f32), radius: f32) -> Div {
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let radius = (bounds.size.height * radius).min(bounds.size.width * 0.27);
        let at = bounds.origin + point(bounds.size.width * middle.0, bounds.size.height * middle.1);
        let ring = |mut path: PathBuilder, radius: Pixels| {
            path.move_to(at - point(radius, px(0.0)));
            for end in [at + point(radius, px(0.0)), at - point(radius, px(0.0))] {
                path.arc_to(point(radius, radius), px(0.0), false, true, end);
            }
            path.close();
            path
        };
        let mut paper = PathBuilder::fill();
        paper.add_polygon(
            &[
                bounds.origin,
                bounds.top_right(),
                bounds.bottom_right(),
                bounds.bottom_left(),
            ],
            true,
        );
        if let Ok(paper) = ring(paper, radius).build() {
            window.paint_path(paper, rgba(page() << 8 | 0xb4));
        }
        for (radius, wide, color) in [
            (radius + px(6.0), 12.0, sheet()),
            (radius + px(20.0), 2.0, accent()),
        ] {
            if let Ok(path) = ring(PathBuilder::stroke(px(wide)), radius).build() {
                window.paint_path(path, rgb(color));
            }
        }
    };
    div()
        .absolute()
        .inset_0()
        .child(canvas(|_, _, _| (), paint).size_full())
}

/// A name written from top to bottom on the accent, as on a shop's sign.
pub fn upright_sign(kanji: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .px(u(7.0))
        .py(u(12.0))
        .bg(rgb(accent()))
        .text_color(rgb(sheet()))
        .text_size(u(24.0))
        .line_height(u(29.0))
        .children(kanji.chars().map(|c| named(c.to_string())))
}

/// The name of a region in kanji.
pub fn kanji(region: &str) -> &'static str {
    match region {
        "human_village" => "人里",
        "forest_of_magic" => "魔法の森",
        "misty_lake" => "霧の湖",
        "scarlet_devil_mansion" => "紅魔館",
        "youkai_mountain" => "妖怪の山",
        "bamboo_forest" => "迷いの竹林",
        "netherworld" => "冥界",
        "former_hell" => "旧地獄",
        "muenzuka" => "無縁塚",
        _ => "博麗神社",
    }
}

/// Lays the page over a backdrop from one side (0 = top, 90 = right) so text
/// reads on it.
pub fn shade(angle: f32, near: u32, far: u32) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(linear_gradient(
            angle,
            linear_color_stop(rgba(page() << 8 | far), 0.0),
            linear_color_stop(rgba(page() << 8 | near), 1.0),
        ))
}

/// What scrolls on the screen under any window.
pub fn page_scroll() -> ScrollHandle {
    SCROLLS.with(|scrolls| scrolls[0].clone())
}

/// Content in the middle of a screen, which scrolls where it has no room.
pub fn scrolled(id: &'static str, content: Div) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .overflow_y_scroll()
        .track_scroll(&page_scroll())
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .my_auto()
                .flex_none()
                .max_w_full()
                .px_4()
                .py_4()
                .child(content),
        )
}

/// The note every fan work has to carry.
pub fn fan_work_note() -> Div {
    div()
        .text_xs()
        .text_color(rgb(soft()))
        .child(words(FAN_WORK))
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

/// The frame of a spell card: a white card with its cost in a red disc and the
/// effect's seal in the caster's colour. Callers add the text.
pub fn spell_card(
    id: impl Into<ElementId>,
    name: &str,
    ap_cost: u32,
    effect: &SpellEffect,
    caster: u32,
    selected: bool,
) -> Stateful<Div> {
    let face = |edge: (u32, f32), ground: u32| Surface {
        ground: ground << 8 | 0xff,
        edge: Some(edge),
        band: None,
        raised: false,
        cut: (1.0, 1.0),
    };
    let edge = match selected {
        true => (accent(), 4.0),
        false => (edge(), 1.5),
    };
    control(id, Role::Button, name.to_string())
        .aria_toggled(toggled(selected))
        .relative()
        .p_3()
        .flex()
        .flex_col()
        .gap_1()
        .text_color(rgb(ink()))
        .child(face(edge, sheet()).behind(1.0))
        .child(
            face((accent(), edge.1.max(2.5)), mist())
                .behind(1.0)
                .invisible()
                .group_hover("key", |s| s.visible()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(cost(ap_cost))
                .child(
                    named(name.to_string())
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .line_height(u(18.0)),
                ),
        )
        .child(
            div()
                .absolute()
                .top(u(38.0))
                .right_2()
                .size(u(24.0))
                .bg(rgb(caster))
                .text_color(rgb(on(caster)))
                .flex()
                .items_center()
                .justify_center()
                .child(named(effect_seal(effect))),
        )
}

/// How bright a colour looks, as WCAG 2.2 defines it.
fn luminance(color: u32) -> f32 {
    let [_, r, g, b] = color.to_be_bytes().map(|v| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The contrast between two colours, from 1 to 21.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// White or dark, whichever reads better on a colour.
pub fn on(color: u32) -> u32 {
    if contrast(0xffffff, color) >= contrast(NIGHT, color) {
        0xffffff
    } else {
        NIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2.2, 1.4.3 and 1.4.11, which EN 301 549 asks of software.
    #[test]
    fn every_text_and_every_edge_has_enough_contrast() {
        for (theme, dark) in [(&LIGHT, false), (&DARK, true)] {
            for ground in [theme.page, theme.mist, theme.sheet] {
                let texts = [
                    theme.ink,
                    theme.soft,
                    theme.ally,
                    theme.foe,
                    theme.errand,
                    theme.sign,
                ];
                let accents = ACCENTS
                    .iter()
                    .map(|(_, day, eve)| if dark { *eve } else { *day });
                for text in texts.into_iter().chain(accents) {
                    let found = contrast(text, ground);
                    assert!(found >= 4.5, "{text:06x} on {ground:06x}: {found:.2}");
                }
                let found = contrast(theme.edge, ground);
                assert!(found >= 3.0, "edge on {ground:06x}: {found:.2}");
            }
        }
        for ground in [RED, RED_DEEP, SIGN] {
            assert!(contrast(0xffffff, ground) >= 4.5);
        }
        // The main action while it can't be used is read as well.
        assert!(contrast(LIGHT.soft, 0xd5dfe7) >= 4.5);
        assert!(contrast(DARK.soft, 0x34465c) >= 4.5);
    }

    #[test]
    fn every_region_has_an_accent_and_a_sign() {
        for zone in hakurei_content::zones() {
            assert!(
                ACCENTS.iter().any(|(name, ..)| *name == zone.id),
                "{}",
                zone.id
            );
        }
    }

    #[test]
    fn contrast_is_counted_as_wcag_does() {
        assert!((contrast(0x000000, 0xffffff) - 21.0).abs() < 0.01);
        assert!((contrast(0x777777, 0xffffff) - 4.48).abs() < 0.01);
    }
}
