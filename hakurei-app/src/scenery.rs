//! Trees, rocks and lanterns of the open world. They are drawn as pictures
//! once for each region, because pictures paint much faster than shapes do.
//!
//! One picture is 64 by 112 map units, as wide as a cell. What it shows stands
//! on the middle of its cell, [`FOOT`] units above the lower edge.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;

use crate::art;

pub const WIDE: f32 = 64.0;
pub const HIGH: f32 = 112.0;
pub const FOOT: f32 = 18.0;
/// How many pictures there are of each kind.
pub const VARIANTS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A round tree, with a crown of leaves or of blossom.
    Round,
    Pine,
    /// A tree without leaves.
    Bare,
    Bamboo,
    Rock,
    /// Rock with fire in its cracks.
    Ember,
    Lantern,
    Mushroom,
    /// Blades of grass.
    Tuft,
    Flowers,
}

/// The colours a region gives its pictures.
#[derive(Clone, Copy)]
pub struct Tint {
    /// The dark and the light side of leaves.
    pub leaves: [u32; 2],
    pub trunk: u32,
    /// The left side, the right side and the top of a rock.
    pub rock: [u32; 3],
    pub flowers: u32,
}

type Key = (&'static str, Kind, u32, bool, u32);

thread_local! {
    static DRAWN: RefCell<HashMap<Key, Option<Arc<RenderImage>>>> = RefCell::default();
}

/// The picture of something that grows in `region`, to be shown with `scale`
/// logical pixels for each map unit. A `faint` one lets show what is behind it.
pub fn picture(
    region: &'static str,
    kind: Kind,
    variant: u32,
    tint: Tint,
    faint: bool,
    scale: f32,
) -> Option<Arc<RenderImage>> {
    let height = art::pixels(HIGH * scale);
    DRAWN.with_borrow_mut(|drawn| {
        drawn
            .entry((region, kind, variant, faint, height))
            .or_insert_with(|| art::draw(&svg(kind, variant, tint, faint), height).map(Arc::new))
            .clone()
    })
}

fn hex(color: u32) -> String {
    format!("#{color:06x}")
}

/// `color` with `part` of 100 of `other` in it.
pub fn mix(color: u32, other: u32, part: u32) -> u32 {
    let channel = |shift: u32| {
        let of = |c: u32| (c >> shift) & 0xff;
        ((of(color) * (100 - part) + of(other) * part) / 100) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn oval(x: f32, y: f32, rx: f32, ry: f32, color: u32) -> String {
    format!(
        r#"<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{}"/>"#,
        hex(color)
    )
}

fn shadow(rx: f32) -> String {
    format!(
        r#"<ellipse cx="33" cy="94" rx="{rx}" ry="{}" fill="black" opacity=".28"/>"#,
        rx * 0.42
    )
}

fn path(d: &str, color: u32) -> String {
    format!(r#"<path d="{d}" fill="{}"/>"#, hex(color))
}

fn svg(kind: Kind, variant: u32, tint: Tint, faint: bool) -> String {
    let Tint {
        leaves: [dark, light],
        trunk,
        rock,
        flowers,
    } = tint;
    let v = variant as f32;
    let bright = mix(light, 0xfff2d8, 16);
    let body = match kind {
        Kind::Round => {
            let top = 34.0 - v * 5.0;
            [
                shadow(19.0),
                path("M29 95 Q31 78 29 62 L36 62 Q35 78 38 95 Z", trunk),
                path(
                    "M33 95 Q35 78 33 62 L36 62 Q35 78 38 95 Z",
                    mix(trunk, 0x140c20, 35),
                ),
                oval(19.0, 62.0, 13.5, 11.0, dark),
                oval(46.0, 61.0, 14.0, 11.5, dark),
                oval(33.0, 66.0, 15.0, 10.0, mix(dark, 0x140c20, 18)),
                oval(33.0, top + 16.0, 19.0, 19.0, dark),
                oval(20.0, 57.0, 10.0, 7.5, light),
                oval(29.0, top + 11.0, 14.5, 13.0, light),
                oval(44.0, 55.0, 8.0, 5.5, light),
                oval(25.0, top + 6.0, 7.5, 5.5, bright),
                oval(16.5, 54.5, 4.5, 2.8, bright),
            ]
            .concat()
        }
        Kind::Pine => {
            let top = 14.0 - v * 5.0;
            let mut out = shadow(17.0) + &path("M30 95 L30 80 L36 80 L36 95 Z", trunk);
            for (i, wide) in [21.0, 17.0, 12.5].into_iter().enumerate() {
                let base = 86.0 - i as f32 * (19.0 + v);
                let tip = if i == 2 { top } else { base - 34.0 };
                let (left, right) = (33.0 - wide, 33.0 + wide);
                let hem = base + 4.0;
                out += &path(
                    &format!(
                        "M33 {tip} Q{} {} {left} {base} Q33 {} {right} {base} Q{} {} 33 {tip} Z",
                        33.0 - wide * 0.35,
                        base - 10.0,
                        hem + 4.0,
                        33.0 + wide * 0.35,
                        base - 10.0
                    ),
                    dark,
                );
                out += &path(
                    &format!(
                        "M33 {tip} Q{} {} {left} {base} Q{} {hem} {} {hem} Q31 {} 33 {tip} Z",
                        33.0 - wide * 0.35,
                        base - 10.0,
                        33.0 - wide * 0.6,
                        33.0 - wide * 0.2,
                        base - 14.0
                    ),
                    light,
                );
            }
            out
        }
        Kind::Bare => {
            let lean = v * 3.0 - 3.0;
            let limb = |d: String, wide: f32| {
                format!(
                    r#"<path d="{d}" fill="none" stroke="{}" stroke-width="{wide}" stroke-linecap="round"/>"#,
                    hex(trunk)
                )
            };
            [
                shadow(12.0),
                path(
                    &format!(
                        "M27 95 Q32 80 {} 52 L{} 52 Q35 80 40 95 Z",
                        31.0 + lean,
                        35.0 + lean
                    ),
                    trunk,
                ),
                limb(
                    format!(
                        "M{} 56 Q{} 42 {} 26",
                        33.0 + lean,
                        34.0 + lean,
                        30.0 + lean * 2.0
                    ),
                    3.2,
                ),
                limb("M32 66 Q20 58 15 42 M20 55 Q14 52 9 52".into(), 2.4),
                limb("M34 60 Q46 54 50 36 M46 49 Q53 47 57 40".into(), 2.4),
                limb(format!("M{} 40 Q40 32 42 22", 33.0 + lean), 1.8),
            ]
            .concat()
        }
        Kind::Bamboo => {
            let mut out = shadow(18.0);
            for (i, x) in [12.0, 23.0, 34.0, 46.0].into_iter().enumerate() {
                let foot = [92.0, 87.0, 97.0, 91.0][i];
                let top = 10.0 + ((variant as usize * 2 + i * 3) % 5) as f32 * 5.0;
                let color = if i % 2 == 0 { dark } else { light };
                out += &format!(
                    r#"<rect x="{x}" y="{top}" width="4" height="{}" rx="1.5" fill="{}"/>"#,
                    foot - top,
                    hex(color)
                );
                let mut joint = top + 14.0;
                while joint < foot - 6.0 {
                    out += &format!(
                        r#"<rect x="{}" y="{joint}" width="5" height="1.6" fill="{}"/>"#,
                        x - 0.5,
                        hex(bright)
                    );
                    joint += 15.0;
                }
                let (cx, low) = (x + 2.0, top + 9.0);
                out += &path(
                    &format!(
                        "M{cx} {top} Q{} {} {} {} Q{} {} {cx} {} Z",
                        cx + 7.0,
                        top - 1.0,
                        cx + 13.0,
                        top + 6.0,
                        cx + 6.0,
                        top + 6.0,
                        top + 4.0
                    ),
                    light,
                );
                out += &path(
                    &format!(
                        "M{cx} {low} Q{} {} {} {} Q{} {} {cx} {} Z",
                        cx - 6.0,
                        low - 2.0,
                        cx - 11.0,
                        low + 7.0,
                        cx - 4.0,
                        low + 5.0,
                        low + 4.0
                    ),
                    bright,
                );
            }
            out
        }
        Kind::Rock | Kind::Ember => {
            let [left, right, top] = rock;
            let peak = 58.0 - v * 9.0;
            let (px, shoulder) = (30.0 + v * 2.0, peak + 12.0);
            let mut out = [
                path(
                    &format!(
                        "M1 94 L10 {} L{px} {peak} L{} {shoulder} L63 94 L33 110 Z",
                        shoulder + 6.0,
                        px + 16.0
                    ),
                    left,
                ),
                path(
                    &format!(
                        "M33 110 L{} {} L{} {shoulder} L63 94 Z",
                        px + 3.0,
                        peak + 22.0,
                        px + 16.0
                    ),
                    right,
                ),
                path(
                    &format!(
                        "M10 {} L{px} {peak} L{} {shoulder} L{} {} Z",
                        shoulder + 6.0,
                        px + 16.0,
                        px + 3.0,
                        peak + 22.0
                    ),
                    top,
                ),
            ]
            .concat();
            if kind == Kind::Ember {
                out += r##"<path d="M14 98 L21 88 L18 80 M44 101 L48 91 L44 85 L50 78" fill="none" stroke="#e8662a" stroke-width="2" stroke-linejoin="round"/>"##;
            }
            out
        }
        Kind::Lantern => {
            let (stone, side) = (mix(rock[2], 0xd8d0dc, 25), rock[1]);
            [
                r##"<defs><radialGradient id="g"><stop offset="0" stop-color="#ffcf7a" stop-opacity=".62"/><stop offset="1" stop-color="#ffb850" stop-opacity="0"/></radialGradient></defs>"##.into(),
                r#"<circle cx="32" cy="66" r="32" fill="url(#g)"/>"#.to_string(),
                path("M22 97 L42 97 L39 91 L25 91 Z", side),
                path("M28 92 L36 92 L36 76 L28 76 Z", stone),
                path("M32 92 L36 92 L36 76 L32 76 Z", side),
                path("M23 77 L41 77 L39 73 L25 73 Z", stone),
                path("M25 73 L39 73 L39 60 L25 60 Z", 0xffd98a),
                path("M25 73 L27.5 73 L27.5 60 L25 60 Z M36.5 73 L39 73 L39 60 L36.5 60 Z", side),
                path("M17 61 Q26 58 32 48 Q38 58 47 61 Z", stone),
                path("M32 48 Q38 58 47 61 L32 61 Z", side),
                oval(32.0, 47.0, 2.4, 2.4, stone),
            ]
            .concat()
        }
        Kind::Mushroom => {
            let mut out = shadow(15.0);
            let cap = mix(0xa35fc4, 0x2c2458, 18);
            for (x, y, r) in [
                (21.0, 93.0, 9.0 + v),
                (43.0, 97.0, 7.0),
                (33.0, 88.0, 14.0 + v * 2.0),
            ] {
                let up = y - r * 1.9;
                out += &path(
                    &format!(
                        "M{} {y} L{} {up} L{} {up} L{} {y} Z",
                        x - r * 0.25,
                        x - r * 0.18,
                        x + r * 0.18,
                        x + r * 0.25
                    ),
                    0xcfc4c8,
                );
                out += &path(
                    &format!(
                        "M{} {} Q{x} {} {} {} Q{x} {} {} {} Z",
                        x - r,
                        up + r * 0.2,
                        up - r * 1.7,
                        x + r,
                        up + r * 0.2,
                        up + r * 0.7,
                        x - r,
                        up + r * 0.2
                    ),
                    cap,
                );
                out += &oval(x - r * 0.35, up - r * 0.35, r * 0.17, r * 0.13, 0xead6f2);
                out += &oval(x + r * 0.25, up - r * 0.15, r * 0.13, r * 0.1, 0xead6f2);
            }
            out
        }
        Kind::Tuft => {
            let x = 22.0 + v * 9.0;
            let blade = |from: f32, to: f32, high: f32, color| {
                path(
                    &format!(
                        "M{} 96 Q{} {} {} {} Q{} {} {} 96 Z",
                        x + from,
                        x + from,
                        96.0 - high * 0.6,
                        x + to,
                        96.0 - high,
                        x + from + 2.0,
                        96.0 - high * 0.5,
                        x + from + 2.4
                    ),
                    color,
                )
            };
            blade(-3.0, -7.0, 8.0, light)
                + &blade(0.0, 0.5, 11.0, bright)
                + &blade(2.5, 7.0, 7.5, light)
        }
        Kind::Flowers => {
            let mut out = String::new();
            for (i, (x, y)) in [
                (17.0, 95.0),
                (31.0, 87.0),
                (45.0, 95.0),
                (33.0, 102.0),
                (24.0, 90.0),
            ]
            .into_iter()
            .enumerate()
            .skip(variant as usize % 2)
            {
                let y = y + ((variant as usize + i) % 3) as f32;
                out += &path(
                    &format!("M{} {y} L{} {} L{} {y} Z", x - 0.7, x, y - 7.0, x + 0.7),
                    light,
                );
                for (dx, dy) in [(-1.9, 0.0), (1.9, 0.0), (0.0, -1.7), (0.0, 1.7)] {
                    out += &oval(x + dx, y - 7.5 + dy, 1.9, 1.7, flowers);
                }
                out += &oval(x, y - 7.5, 1.2, 1.1, 0xfff0c0);
            }
            out
        }
    };
    let opacity = if faint { 0.35 } else { 1.0 };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDE} {HIGH}"><g opacity="{opacity}">{body}</g></svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_grows_can_be_drawn() {
        let tint = Tint {
            leaves: [0x224433, 0x336644],
            trunk: 0x553322,
            rock: [0x666666, 0x444444, 0x888888],
            flowers: 0xffccdd,
        };
        use Kind::*;
        for kind in [
            Round, Pine, Bare, Bamboo, Rock, Ember, Lantern, Mushroom, Tuft, Flowers,
        ] {
            for variant in 0..VARIANTS {
                let image = art::draw(&svg(kind, variant, tint, false), 112).expect("drawn");
                let shown = image.as_bytes(0).unwrap().iter().any(|byte| *byte != 0);
                assert!(shown, "{kind:?} {variant} is empty");
            }
        }
    }
}
