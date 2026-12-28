//! Trees, rocks and lanterns of the open world. They are drawn as pictures
//! once for each region, because pictures paint much faster than shapes do.
//!
//! One picture is 64 by 112 map units, as wide as a cell. What it shows stands
//! on the middle of its cell, [`FOOT`] units above the lower edge.

use std::sync::Arc;

use gpui::RenderImage;

use crate::danmaku::noise;
use crate::diorama::{self, Finish};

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

/// The picture of something that grows in `region`, or the ground texture or
/// building part of that name.
pub fn picture(
    region: &'static str,
    kind: Kind,
    variant: u32,
    tint: Tint,
    faint: bool,
    blur: u8,
) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        leafy: matches!(kind, Kind::Round | Kind::Pine),
        flat: matches!(kind, Kind::Tuft | Kind::Flowers),
        faint,
        blur,
    };
    let variant = variant + kind as u32 * VARIANTS;
    diorama::sprite(region, "grows", variant, HIGH as u32, finish, || {
        svg(kind, variant % VARIANTS, tint)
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

fn path(d: &str, color: u32) -> String {
    format!(r#"<path d="{d}" fill="{}"/>"#, hex(color))
}

fn svg(kind: Kind, variant: u32, tint: Tint) -> String {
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
            let mut out = path("M30 95 L30 80 L36 80 L36 95 Z", trunk);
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
            let mut out = String::new();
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
                path("M22 97 L42 97 L39 91 L25 91 Z", side),
                path("M28 92 L36 92 L36 76 L28 76 Z", stone),
                path("M32 92 L36 92 L36 76 L32 76 Z", side),
                path("M23 77 L41 77 L39 73 L25 73 Z", stone),
                path("M25 73 L39 73 L39 60 L25 60 Z", 0xffd98a),
                path(
                    "M25 73 L27.5 73 L27.5 60 L25 60 Z M36.5 73 L39 73 L39 60 L36.5 60 Z",
                    side,
                ),
                path("M17 61 Q26 58 32 48 Q38 58 47 61 Z", stone),
                path("M32 48 Q38 58 47 61 L32 61 Z", side),
                oval(32.0, 47.0, 2.4, 2.4, stone),
            ]
            .concat()
        }
        Kind::Mushroom => {
            let mut out = String::new();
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
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDE} {HIGH}">{body}</svg>"#)
}

/// A detail that lies on a cell, 64 by 32: only what is lighter or darker than
/// the ground, so that it fits every colour.
pub fn detail(ground: Ground, variant: u32, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        flat: true,
        blur,
        ..Finish::default()
    };
    let name = match ground {
        Ground::Grass => "grass",
        Ground::Earth => "earth",
        Ground::Boards => "boards",
        Ground::Water => "water",
    };
    diorama::sprite("", name, variant, 32, finish, || {
        detail_svg(ground, variant)
    })
}

/// What the ground of a cell is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Grass,
    Earth,
    Boards,
    Water,
}

fn detail_svg(ground: Ground, variant: u32) -> String {
    let seed = variant * 64 + ground as u32 * 4096;
    let mut out = String::new();
    let mut speck = |x: f32, y: f32, w: f32, h: f32, light: bool, opacity: f32| {
        let color = if light { "#fff3c8" } else { "#0c0a24" };
        out += &format!(
            r#"<rect x="{}" y="{}" width="{w}" height="{h}" fill="{color}" opacity="{opacity:.2}"/>"#,
            x.round(),
            y.round()
        );
    };
    // Spots all over the diamond.
    let count = match ground {
        Ground::Grass => 34,
        Ground::Earth => 30,
        Ground::Boards => 0,
        Ground::Water => 9,
    };
    for i in 0..count {
        let (u, v) = (noise(seed + i, 11), noise(seed + i, 12));
        let (x, y) = (32.0 + (u - v) * 30.0, (u + v) * 15.0 + 1.0);
        let light = noise(seed + i, 13) > 0.5;
        match ground {
            Ground::Grass => {
                // A blade with its shadow, or a darker patch.
                if i % 5 == 0 {
                    speck(x - 2.0, y, 5.0, 2.0, false, 0.12);
                } else {
                    speck(x, y - 1.0, 1.0, 2.0, light, if light { 0.2 } else { 0.26 });
                    speck(x + 1.0, y, 1.0, 1.0, false, 0.18);
                }
            }
            Ground::Earth => {
                // A stone: light above, dark below.
                let w = 2.0 + (noise(seed + i, 14) * 4.0).floor();
                speck(
                    x - w / 2.0,
                    y,
                    w,
                    2.0,
                    light,
                    if light { 0.16 } else { 0.1 },
                );
                speck(x - w / 2.0, y + 2.0, w, 1.0, false, 0.22);
            }
            _ => {
                let w = 5.0 + noise(seed + i, 14) * 9.0;
                speck(
                    x - w / 2.0,
                    y,
                    w,
                    1.0,
                    light,
                    if light { 0.24 } else { 0.18 },
                );
            }
        }
    }
    if ground == Ground::Boards {
        for i in 1..8 {
            let t = i as f32 / 8.0;
            let line = |shift: f32, color: &str, opacity: f32| {
                format!(
                    r#"<path d="M{} {} L{} {}" stroke="{color}" stroke-width="1" opacity="{opacity}"/>"#,
                    32.0 * t,
                    16.0 + 16.0 * t + shift,
                    32.0 + 32.0 * t,
                    16.0 * t + shift
                )
            };
            out += &line(0.0, "#0c0a24", 0.34);
            out += &line(1.2, "#fff3c8", 0.16);
        }
    }
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 32">{out}</svg>"#)
}

/// How far a building's picture reaches above the ground, and over the sides of
/// the cells it stands on, in map units.
const WALL: f32 = 40.0;
pub const EAVES: f32 = 18.0;

/// Size of the picture of a building of `x` by `y` cells: its width, its height
/// and how far the middle of its first cell lies under its upper edge.
pub fn building_size((x, y): (i32, i32)) -> (f32, f32, f32) {
    let (x, y) = (x as f32, y as f32);
    let rise = WALL + x.min(y) * 15.0 + 8.0;
    let wide = (x + y) * 32.0 + EAVES * 2.0;
    (wide, (x + y) * 16.0 + rise + 4.0, rise + 16.0)
}

/// A hall with a tiled roof over `size` cells.
pub fn building(
    region: &'static str,
    size: (i32, i32),
    walls: [u32; 2],
    roof: u32,
    blur: u8,
) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        // Its sides have their own light.
        flat: true,
        ..Finish::default()
    };
    let variant = (size.0 * 100 + size.1) as u32;
    let high = building_size(size).1.round() as u32;
    diorama::sprite(region, "building", variant, high, finish, || {
        building_svg(region, size, walls, roof)
    })
}

fn building_svg(region: &str, size: (i32, i32), walls: [u32; 2], roof: u32) -> String {
    let (wide, high, first) = building_size(size);
    let mood = diorama::mood(region);
    let (nx, ny) = (size.0 as f32, size.1 as f32);
    // From cells, counted from the back corner, and height to the picture.
    let left = ny * 32.0 + EAVES;
    let at =
        move |x: f32, y: f32, z: f32| (left + (x - y) * 32.0, first - 16.0 + (x + y) * 16.0 - z);
    let area = |points: &[(f32, f32)], color: u32| {
        let d: Vec<_> = points
            .iter()
            .map(|(x, y)| format!("{x:.1} {y:.1}"))
            .collect();
        path(&format!("M{} Z", d.join(" L")), color)
    };
    let line = |a: (f32, f32), b: (f32, f32), color: u32, w: f32| {
        format!(
            r#"<path d="M{:.1} {:.1} L{:.1} {:.1}" stroke="{}" stroke-width="{w}"/>"#,
            a.0,
            a.1,
            b.0,
            b.1,
            hex(color)
        )
    };
    let mut out = String::new();
    let timber = 0x4a2a22;
    // Two sides can be seen: the one along x at the front left has the light.
    for lit in [true, false] {
        let cells = if lit { nx } else { ny };
        let side = |t: f32, z: f32| {
            if lit {
                at(t, ny, z)
            } else {
                at(nx, cells - t, z)
            }
        };
        let shade = |c: u32| {
            if lit {
                mix(c, mood.sun, 16)
            } else {
                mix(c, mood.shade, 42)
            }
        };
        let panel = |a: f32, b: f32, low: f32, high: f32| {
            [side(a, low), side(b, low), side(b, high), side(a, high)]
        };
        out += &area(&panel(0.0, cells, 0.0, WALL), shade(walls[0]));
        out += &area(&panel(0.0, cells, 0.0, 6.0), shade(0x6f6a78));
        out += &line(side(0.0, 6.0), side(cells, 6.0), shade(0xa8a2ac), 1.0);
        let bays = cells as i32 * 2;
        for i in 0..bays {
            let a = i as f32 / 2.0;
            // Paper screens with lamps behind them, except at the corners.
            if (1..bays - 1).contains(&i) {
                let (a, b) = (a + 0.05, a + 0.45);
                out += &area(
                    &panel(a, b, 9.0, 29.0),
                    if lit { 0xffd98c } else { 0xffc46a },
                );
                out += &area(
                    &panel(a, b, 9.0, 14.0),
                    if lit { 0xffbf62 } else { 0xf09a48 },
                );
                for t in [0.33, 0.66] {
                    let x = a + (b - a) * t;
                    out += &line(side(x, 9.0), side(x, 29.0), shade(timber), 1.0);
                }
                for z in [14.0, 19.0, 24.0] {
                    out += &line(side(a, z), side(b, z), shade(timber), 1.0);
                }
            }
        }
        for i in 0..=bays {
            let x = i as f32 / 2.0;
            out += &line(side(x, 0.0), side(x, WALL), shade(timber), 3.0);
        }
        out += &line(side(0.0, 31.0), side(cells, 31.0), shade(timber), 2.5);
        // The eaves keep the light from the top of the wall.
        out += &format!(
            r#"<g opacity=".5">{}</g>"#,
            area(&panel(0.0, cells, 31.0, WALL), mood.shade)
        );
    }
    // A roof with four slopes that meet in a ridge.
    let over = 0.42;
    let rise = nx.min(ny) * 15.0;
    let inset = nx.min(ny) / 2.0;
    let (low, top) = (WALL - 6.0, WALL + rise);
    let eave = |x: f32, y: f32| at(x, y, low);
    let (west, south, east) = (
        eave(-over, ny + over),
        eave(nx + over, ny + over),
        eave(nx + over, -over),
    );
    let north = eave(-over, -over);
    let (ridge_a, ridge_b) = if nx >= ny {
        (at(inset, ny / 2.0, top), at(nx - inset, ny / 2.0, top))
    } else {
        (at(nx / 2.0, ny - inset, top), at(nx / 2.0, inset, top))
    };
    // The near ends of the ridge for the two slopes that can be seen.
    let (sunny, shady) = if nx >= ny {
        (
            [west, south, ridge_b, ridge_a],
            [south, east, ridge_b, ridge_b],
        )
    } else {
        (
            [west, south, ridge_a, ridge_a],
            [south, east, ridge_b, ridge_a],
        )
    };
    out += &area(
        &[north, west, ridge_a, ridge_b, east],
        mix(roof, mood.shade, 30),
    );
    let between =
        |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let slopes = [
        (sunny, mix(roof, mood.sun, 24), nx),
        (shady, mix(roof, mood.shade, 34), ny),
    ];
    for ([a, b, c, d], color, cells) in slopes {
        out += &area(&[a, b, c, d], color);
        let rows = (cells as u32) * 9;
        for i in 0..=rows {
            let t = i as f32 / rows as f32;
            let (foot, head) = (between(a, b, t), between(d, c, t));
            out += &line(foot, head, mix(color, mood.shade, 34), 1.4);
            let next = (foot.0 + 1.3, foot.1);
            out += &line(next, (head.0 + 1.3, head.1), mix(color, mood.sun, 24), 0.8);
        }
        // The edge of the eaves is thick.
        let drop = |p: (f32, f32)| (p.0, p.1 + 4.0);
        out += &area(&[a, b, drop(b), drop(a)], mix(color, mood.shade, 48));
        out += &line(a, b, mix(color, mood.sun, 45), 1.2);
    }
    let cap = mix(roof, mood.shade, 30);
    let bright = mix(roof, mood.sun, 50);
    for (a, b) in [
        (ridge_a, ridge_b),
        (south, sunny[2]),
        (west, ridge_a),
        (east, ridge_b),
    ] {
        out += &line(a, b, cap, 5.0);
        out += &line((a.0, a.1 - 1.8), (b.0, b.1 - 1.8), bright, 1.4);
    }
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} {high}">{out}</svg>"#)
}

/// Size of the picture of a torii. Its foot is at the middle of the lower edge.
pub const TORII: (f32, f32) = (112.0, 100.0);

pub fn torii(region: &'static str, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    diorama::sprite(region, "torii", 0, TORII.1 as u32, finish, || {
        let post = |x: f32| {
            path(
                &format!("M{x} 96 L{} 96 L{} 24 L{} 24 Z", x + 9.0, x + 8.0, x + 1.5),
                0xc9382f,
            ) + &path(
                &format!(
                    "M{} 96 L{} 96 L{} 24 L{} 24 Z",
                    x + 5.5,
                    x + 9.0,
                    x + 8.0,
                    x + 5.0
                ),
                0x8f2430,
            ) + &path(
                &format!("M{} 97 L{} 97 L{} 88 L{x} 88 Z", x - 1.0, x + 10.0, x + 9.0),
                0x2b2330,
            )
        };
        let paper = |x: f32| {
            path(
                &format!(
                    "M{x} 45 L{} 45 L{} 50 L{} 50 L{} 56 L{} 56 L{} 50 L{x} 50 Z",
                    x + 4.0,
                    x + 4.0,
                    x + 6.0,
                    x + 6.0,
                    x + 2.0,
                    x + 2.0
                ),
                0xf6efe2,
            )
        };
        let body = [
            path("M14 40 L98 40 L98 33 L14 33 Z", 0xc9382f),
            path("M14 40 L98 40 L98 37.5 L14 37.5 Z", 0x8f2430),
            post(24.0),
            post(79.0),
            path("M50 33 L62 33 L62 22 L50 22 Z", 0x5a1d2a),
            path("M52 31 L60 31 L60 24 L52 24 Z", 0xe8c66a),
            path("M6 23 Q56 27 106 23 L107 17 Q56 21 5 17 Z", 0xc9382f),
            path("M3 17 Q56 22 109 17 L112 8 Q56 15 0 8 Z", 0x2f2636),
            path("M30 43 Q56 52 82 43 L82 40 L30 40 Z", 0xd9c08a),
            paper(40.0),
            paper(54.0),
            paper(68.0),
        ]
        .concat();
        let (wide, high) = TORII;
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} {high}">{body}</svg>"#
        )
    })
}

/// Size of the picture of a donation box.
pub const BOX: (f32, f32) = (52.0, 46.0);

pub fn donation_box(region: &'static str, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    diorama::sprite(region, "box", 0, BOX.1 as u32, finish, || {
        let mut body = [
            path("M2 19 L26 31 L26 44 L2 32 Z", 0x9a6234),
            path("M26 31 L50 19 L50 32 L26 44 Z", 0x6a3f24),
            path("M0 15 L26 2 L52 15 L26 28 Z", 0xb98248),
            path("M0 15 L26 28 L26 32 L0 19 Z", 0xa86f3c),
            path("M26 28 L52 15 L52 19 L26 32 Z", 0x744628),
            path("M7 15 L26 5.5 L45 15 L26 24.5 Z", 0x2a1820),
        ]
        .concat();
        // The bars that the coins fall through.
        for i in 0..4 {
            let shift = i as f32 * 4.6;
            let (x, y) = (11.0 + shift, 13.2 - shift / 2.0);
            body += &format!(
                r##"<path d="M{x} {y} L{} {}" stroke="#c98f52" stroke-width="1.8"/>"##,
                x + 18.0,
                y + 9.0
            );
        }
        let (wide, high) = BOX;
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} {high}">{body}</svg>"#
        )
    })
}

/// One picture of a landmark or a person, standing on the middle of its lower
/// edge.
fn stand(
    region: &'static str,
    name: &'static str,
    variant: u32,
    size: (f32, f32),
    finish: Finish,
    body: impl FnOnce() -> String,
) -> Option<Arc<RenderImage>> {
    let (wide, high) = size;
    diorama::sprite(region, name, variant, high as u32, finish, || {
        let body = body();
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} {high}">{body}</svg>"#
        )
    })
}

/// The cherry tree of the Netherworld, which is larger than any other.
pub const GREAT_TREE: (f32, f32) = (150.0, 156.0);

pub fn great_tree(region: &'static str, tint: Tint, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        leafy: true,
        blur,
        ..Finish::default()
    };
    stand(region, "great tree", 0, GREAT_TREE, finish, || {
        let [dark, light] = tint.leaves;
        let trunk = mix(tint.trunk, 0x2a1c30, 30);
        let mut body = path(
            "M56 154 Q66 146 66 112 Q60 92 42 78 L48 74 Q64 84 71 96 Q72 80 70 62 L80 62 Q79 82 83 98 Q92 86 106 78 L111 83 Q94 95 88 114 Q87 146 98 154 L84 151 L76 155 L68 151 Z",
            trunk,
        );
        for (x, y, r) in [
            (32.0, 76.0, 27.0),
            (118.0, 78.0, 27.0),
            (52.0, 54.0, 32.0),
            (100.0, 54.0, 32.0),
            (75.0, 36.0, 34.0),
        ] {
            body += &oval(x, y, r, r * 0.74, dark);
        }
        for (x, y, r) in [
            (26.0, 71.0, 19.0),
            (112.0, 72.0, 19.0),
            (46.0, 48.0, 23.0),
            (94.0, 47.0, 22.0),
            (69.0, 29.0, 25.0),
        ] {
            body += &oval(x, y, r, r * 0.66, light);
        }
        body
    })
}

/// A signpost, or a standing stone.
pub const MARKER: (f32, f32) = (46.0, 48.0);

pub fn marker(region: &'static str, stone: bool, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    stand(region, "marker", stone.into(), MARKER, finish, || {
        if stone {
            [
                path("M7 46 L39 46 L36 40 L10 40 Z", 0x77747e),
                path("M12 41 L34 41 L33 12 Q23 3 13 12 Z", 0xaaa8b2),
                path("M26 41 L34 41 L33 12 Q30 9 26 8 Z", 0x85828e),
                path(
                    "M18 16 L20 16 L20 34 L18 34 Z M23 18 L24.5 18 L24.5 31 L23 31 Z",
                    0x5f5c6a,
                ),
            ]
            .concat()
        } else {
            [
                path("M20 46 L26 46 L25 6 L21 6 Z", 0x7a4d2c),
                path("M5 12 L36 12 L43 19 L36 26 L5 26 Z", 0xb58350),
                path("M5 23 L38 23 L36 26 L5 26 Z", 0x7a4d2c),
                path(
                    "M10 16 L31 16 L31 17.5 L10 17.5 Z M10 20 L26 20 L26 21.5 L10 21.5 Z",
                    0x6d4526,
                ),
            ]
            .concat()
        }
    })
}

/// Another player: a stranger in a wide straw hat.
pub const TRAVELLER: (f32, f32) = (46.0, 60.0);

pub fn traveller(region: &'static str, robe: u32, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    stand(region, "traveller", robe, TRAVELLER, finish, || {
        let ink = 0x2a2230;
        [
            path("M16 28 L30 28 L38 60 L8 60 Z", ink),
            path("M17 29 L29 29 L36 58 L10 58 Z", robe),
            path("M24 29 L29 29 L36 58 L28 58 Z", mix(robe, ink, 25)),
            path("M15 41 L31 41 L32 45 L14 45 Z", mix(robe, ink, 55)),
            oval(23.0, 22.0, 11.5, 11.0, ink),
            oval(23.0, 22.0, 10.3, 9.8, 0xf6ddc8),
            oval(19.0, 25.0, 1.4, 2.2, ink),
            oval(27.0, 25.0, 1.4, 2.2, ink),
            path("M1 21 L23 0 L45 21 Q23 27 1 21 Z", ink),
            path("M3.5 20 L23 1.8 L42.5 20 Q23 25 3.5 20 Z", 0xd9b878),
            path("M23 1.8 L42.5 20 Q33 23 26 23 Z", 0xb08c50),
        ]
        .concat()
    })
}

/// One cell of a wall that no roof covers.
pub const WALL_CELL: (f32, f32) = (64.0, 74.0);

pub fn wall(
    region: &'static str,
    walls: [u32; 2],
    roof: u32,
    window: bool,
    blur: u8,
) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        // The next cell goes on where this one ends, so it has no rim.
        flat: true,
        blur,
        ..Finish::default()
    };
    // Colours blend near a border, and each blend has its own picture.
    let variant = walls[0] << 1 | u32::from(window);
    stand(region, "wall", variant, WALL_CELL, finish, || {
        let mood = diorama::mood(region);
        let mut body = String::new();
        for lit in [true, false] {
            // Along the side from its left end, and up.
            let at = |t: f32, z: f32| match lit {
                true => (32.0 * t, 58.0 + 16.0 * t - z),
                false => (32.0 + 32.0 * t, 74.0 - 16.0 * t - z),
            };
            let area = |a: f32, b: f32, low: f32, high: f32, color: u32| {
                let d: Vec<_> = [at(a, low), at(b, low), at(b, high), at(a, high)]
                    .iter()
                    .map(|(x, y)| format!("{x} {y}"))
                    .collect();
                path(&format!("M{} Z", d.join(" L")), color)
            };
            let plain = match lit {
                true => mix(walls[0], mood.sun, 14),
                false => mix(walls[1], mood.shade, 36),
            };
            let joint = mix(plain, mood.shade, 34);
            body += &area(0.0, 1.0, 0.0, 34.0, plain);
            // Courses of stone.
            for row in 0..5 {
                let z = row as f32 * 6.4;
                body += &area(0.0, 1.0, z, z + 1.1, joint);
                for i in 0..3 {
                    let t = (i as f32 + (row % 2) as f32 * 0.5) / 3.0;
                    body += &area(t, t + 0.03, z, z + 6.4, joint);
                }
            }
            if window {
                body += &area(0.32, 0.68, 8.0, 26.0, mix(plain, mood.shade, 70));
                body += &area(0.37, 0.63, 10.0, 24.0, 0xffc46a);
                body += &area(0.485, 0.515, 10.0, 24.0, mix(plain, mood.shade, 70));
            }
            let eaves = mix(roof, if lit { mood.sun } else { mood.shade }, 26);
            body += &area(0.0, 1.0, 32.0, 42.0, eaves);
            body += &area(0.0, 1.0, 32.0, 34.0, mix(eaves, mood.shade, 50));
            body += &area(0.0, 1.0, 41.0, 42.0, mix(eaves, mood.sun, 40));
        }
        body += &path("M0 16 L32 0 L64 16 L32 32 Z", mix(roof, mood.shade, 12));
        for i in 1..6 {
            let t = i as f32 / 6.0;
            body += &format!(
                r#"<path d="M{} {} L{} {}" stroke="{}" stroke-width="1"/>"#,
                32.0 * t,
                16.0 + 16.0 * t,
                32.0 + 32.0 * t,
                16.0 * t,
                hex(mix(roof, mood.shade, 38))
            );
        }
        body
    })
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
                let image = crate::art::draw(&svg(kind, variant, tint), 112).expect("drawn");
                let shown = image.as_bytes(0).unwrap().iter().any(|byte| *byte != 0);
                assert!(shown, "{kind:?} {variant} is empty");
            }
        }
    }
}
