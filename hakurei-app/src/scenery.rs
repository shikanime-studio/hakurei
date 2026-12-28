//! Lanterns, buildings and landmarks of the open world, and what lies on its
//! ground. They are drawn as pictures once for each region, because pictures
//! paint much faster than shapes do. Trees and rocks are in `plants`.
//!
//! One picture is 64 by 112 map units, as wide as a cell. What it shows stands
//! on the middle of its cell, [`FOOT`] units above the lower edge.

use std::sync::Arc;

use gpui::RenderImage;

use crate::diorama::{self, Finish};

pub const WIDE: f32 = 64.0;
pub const HIGH: f32 = 112.0;
pub const FOOT: f32 = 18.0;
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
    Bush,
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
    pub grass: u32,
}

impl Kind {
    /// The sheet in `plants` that shows it. The others are drawn here.
    pub fn sheet(self) -> Option<&'static str> {
        match self {
            Kind::Round => Some("broad"),
            Kind::Pine => Some("pine"),
            Kind::Bare => Some("bare"),
            Kind::Bamboo => Some("bamboo"),
            Kind::Rock | Kind::Ember => Some("rock"),
            Kind::Bush => Some("bush"),
            Kind::Tuft => Some("tuft"),
            Kind::Flowers => Some("flowers"),
            Kind::Lantern | Kind::Mushroom => None,
        }
    }
}

pub fn lantern(region: &'static str, tint: Tint, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    let body = || lantern_svg(tint.rock);
    stand(region, "lantern", 0, (WIDE, HIGH), finish, body)
}

pub fn mushrooms(region: &'static str, variant: u32, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    let body = || mushrooms_svg(variant as f32);
    stand(region, "mushrooms", variant, (WIDE, HIGH), finish, body)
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

fn lantern_svg(rock: [u32; 3]) -> String {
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

fn mushrooms_svg(v: f32) -> String {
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

/// How far a building's picture reaches above the ground, and over the sides of
/// the cells it stands on, in map units.
const WALL: f32 = 40.0;
pub const EAVES: f32 = 32.0;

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
    let between =
        |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    // The slopes hang through between ridge and eaves, and the corners of the
    // eaves rise. `t` runs along the eaves and `s` up the slope.
    let bent = |[a, b, c, d]: [(f32, f32); 4], t: f32, s: f32| {
        let (x, y) = between(between(a, b, t), between(d, c, t), s);
        let corner = (t * 2.0 - 1.0).powi(4) * (1.0 - s).powi(2);
        (x, y + s * (1.0 - s) * rise * 0.9 - corner * 9.0)
    };
    let part = |i: usize, of: usize| i as f32 / of as f32;
    let thread = |points: &[(f32, f32)], color: u32, w: f32| {
        let d: Vec<_> = points
            .iter()
            .map(|(x, y)| format!("{x:.1} {y:.1}"))
            .collect();
        format!(
            r#"<path d="M{}" fill="none" stroke="{}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round"/>"#,
            d.join(" L"),
            hex(color)
        )
    };
    let raised = |(x, y): (f32, f32)| (x, y - 9.0);
    out += &area(
        &[north, raised(west), ridge_a, ridge_b, raised(east)],
        mix(roof, mood.shade, 30),
    );
    let slopes = [
        (sunny, mix(roof, mood.sun, 24), nx),
        (shady, mix(roof, mood.shade, 34), ny),
    ];
    const BENDS: usize = 14;
    for (slope, color, cells) in slopes {
        let eaves: Vec<_> = (0..=BENDS)
            .map(|i| bent(slope, part(i, BENDS), 0.0))
            .collect();
        let up = |t: f32| (0..=BENDS).map(move |i| bent(slope, t, part(i, BENDS)));
        let mut outline = eaves.clone();
        outline.extend(up(1.0));
        outline.extend(up(0.0).collect::<Vec<_>>().into_iter().rev());
        out += &area(&outline, color);
        let rows = cells as usize * 9;
        for i in 0..=rows {
            let row: Vec<_> = up(part(i, rows)).collect();
            out += &thread(&row, mix(color, mood.shade, 34), 1.4);
            let beside: Vec<_> = row.iter().map(|(x, y)| (x + 1.3, *y)).collect();
            out += &thread(&beside, mix(color, mood.sun, 24), 0.8);
        }
        // The edge of the eaves is thick.
        let mut edge = eaves.clone();
        edge.extend(eaves.iter().rev().map(|(x, y)| (*x, y + 4.0)));
        out += &area(&edge, mix(color, mood.shade, 48));
        out += &thread(&eaves, mix(color, mood.sun, 45), 1.2);
    }
    let cap = mix(roof, mood.shade, 30);
    let bright = mix(roof, mood.sun, 50);
    let hip = |slope: [(f32, f32); 4], t: f32| -> Vec<_> {
        (0..=BENDS)
            .map(|i| bent(slope, t, part(i, BENDS)))
            .collect()
    };
    for ridge in [
        vec![ridge_a, ridge_b],
        hip(sunny, 1.0),
        hip(sunny, 0.0),
        hip(shady, 1.0),
    ] {
        out += &thread(&ridge, cap, 5.0);
        let above: Vec<_> = ridge.iter().map(|(x, y)| (*x, y - 1.8)).collect();
        out += &thread(&above, bright, 1.4);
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

/// One cell of a building with wings, which no single roof can cover.
pub const WALL_CELL: (f32, f32) = (64.0, 94.0);

/// `near` tells which cells around it belong to the building as well: bit
/// `(y + 1) * 3 + x + 1` for the one at `x`, `y` from here.
pub fn wall(
    region: &'static str,
    walls: [u32; 2],
    roof: u32,
    window: bool,
    near: u16,
    blur: u8,
) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        // The next cell goes on where this one ends, so it has no rim.
        flat: true,
        blur,
        ..Finish::default()
    };
    let near = near | 1 << 4;
    let has = move |x: i32, y: i32| near & 1 << ((y + 1) * 3 + x + 1) != 0;
    // Colours blend near a border, and each blend has its own picture.
    let [_, r, g, b] = walls[0].to_be_bytes().map(|v| u32::from(v) >> 3);
    let tint = r << 10 | g << 5 | b;
    let variant = tint << 10 | u32::from(near) << 1 | u32::from(window);
    stand(region, "wall", variant, WALL_CELL, finish, || {
        const LOW: f32 = 36.0;
        const TOP: f32 = 54.0;
        let mood = diorama::mood(region);
        let mut body = String::new();
        // From the middle of the cell, in cells, and up.
        let at = |x: f32, y: f32, z: f32| ((x - y + 1.0) * 32.0, 78.0 + (x + y) * 16.0 - z);
        let area = |points: &[(f32, f32)], color: u32| {
            let d: Vec<_> = points
                .iter()
                .map(|(x, y)| format!("{x:.1} {y:.1}"))
                .collect();
            path(&format!("M{} Z", d.join(" L")), color)
        };
        for lit in [true, false] {
            if if lit { has(0, 1) } else { has(1, 0) } {
                continue;
            }
            // Along the side from its left end.
            let side = |t: f32, z: f32| match lit {
                true => at(t - 0.5, 0.5, z),
                false => at(0.5, 0.5 - t, z),
            };
            let panel = |a: f32, b: f32, low: f32, high: f32, color: u32| {
                let points = [side(a, low), side(b, low), side(b, high), side(a, high)];
                area(&points, color)
            };
            let plain = match lit {
                true => mix(walls[0], mood.sun, 14),
                false => mix(walls[1], mood.shade, 36),
            };
            let joint = mix(plain, mood.shade, 16);
            body += &panel(0.0, 1.0, 0.0, LOW, plain);
            for row in 0..7 {
                let z = 1.0 + row as f32 * 5.0;
                body += &panel(0.0, 1.0, z, z + 0.7, joint);
                for i in 0..4 {
                    let t = (i as f32 + (row % 2) as f32 * 0.5) / 4.0;
                    body += &panel(t, t + 0.018, z, z + 5.0, joint);
                }
            }
            body += &panel(0.0, 1.0, 0.0, 5.0, mix(plain, mood.shade, 34));
            if window {
                // A tall window under a round arch.
                let arch = |half: f32, low: f32, high: f32, color: u32| {
                    let mut points = vec![side(0.5 - half, low)];
                    points.extend((0..=10).map(|i| {
                        let turn = std::f32::consts::PI * (1.0 - i as f32 / 10.0);
                        side(0.5 + turn.cos() * half, high + turn.sin() * half * 34.0)
                    }));
                    points.push(side(0.5 + half, low));
                    area(&points, color)
                };
                let frame = mix(plain, mood.shade, 64);
                body += &arch(0.19, 8.0, 21.0, frame);
                body += &arch(0.14, 9.5, 21.0, 0xffc46a);
                body += &panel(0.485, 0.515, 9.0, 25.0, frame);
                body += &panel(0.36, 0.64, 16.0, 17.0, frame);
            }
            // The eaves keep the light from the top of the wall.
            for i in 0..5 {
                let z = LOW - 9.0 + i as f32 * 1.8;
                let dark = mix(plain, mood.shade, 14 + i * 10);
                body += &panel(0.0, 1.0, z, z + 1.9, dark);
            }
        }
        // The roof rises from the outer edges of the building.
        let height = |x: i32, y: i32| {
            let all = has(x, 0) && has(0, y) && has(x, y);
            if all { TOP } else { LOW }
        };
        let point = |x: i32, y: i32| {
            // It reaches a little over the wall.
            let over = |v: i32, open: bool| v as f32 * if open { 0.58 } else { 0.5 };
            let open = height(x, y) == LOW;
            let (sx, sy) = (over(x, open && !has(x, 0)), over(y, open && !has(0, y)));
            let drop = if open { 3.0 } else { 0.0 };
            at(sx, sy, height(x, y) - drop)
        };
        const ROUND: [(i32, i32); 8] = [
            (-1, -1),
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
        ];
        let middle = at(0.0, 0.0, TOP);
        for i in 0..8 {
            let (a, b) = (ROUND[i], ROUND[(i + 1) % 8]);
            let (from, to) = (point(a.0, a.1), point(b.0, b.1));
            let flat = height(a.0, a.1) == TOP && height(b.0, b.1) == TOP;
            // How much it falls to the lower left and to the lower right.
            let (p, q) = (height(a.0, a.1) - TOP, height(b.0, b.1) - TOP);
            let turn = (a.0 * b.1 - a.1 * b.0) as f32;
            let to_right = -(p * b.1 as f32 - q * a.1 as f32) / turn / (TOP - LOW);
            let to_left = -(q * a.0 as f32 - p * b.0 as f32) / turn / (TOP - LOW);
            let lit = to_left * 22.0 - to_right * 30.0 - 4.0;
            let color = match lit > 0.0 {
                true => mix(roof, mood.sun, lit as u32),
                false => mix(roof, mood.shade, -lit as u32),
            };
            body += &area(&[from, to, middle], color);
            // Seams would show between the parts.
            body += &format!(
                r#"<path d="M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Z" fill="none" stroke="{}" stroke-width="0.6"/>"#,
                from.0,
                from.1,
                to.0,
                to.1,
                middle.0,
                middle.1,
                hex(color)
            );
            // Rows of tiles along the slope.
            let toward =
                |p: (f32, f32), t: f32| (p.0 + (middle.0 - p.0) * t, p.1 + (middle.1 - p.1) * t);
            for row in 1..5 {
                let t = row as f32 / 5.0;
                let (p, q) = (toward(from, t), toward(to, t));
                body += &format!(
                    r#"<path d="M{:.1} {:.1} L{:.1} {:.1}" stroke="{}" stroke-width="0.8" opacity="0.5"/>"#,
                    p.0,
                    p.1,
                    q.0,
                    q.1,
                    hex(mix(color, mood.shade, 36))
                );
            }
            let front = a.1 == 1 && b.1 == 1 || a.0 == 1 && b.0 == 1;
            if front && !flat && height(a.0, a.1) == LOW && height(b.0, b.1) == LOW {
                let under = |p: (f32, f32)| (p.0, p.1 + 3.0);
                let edge = [from, to, under(to), under(from)];
                body += &area(&edge, mix(color, mood.shade, 48));
            }
        }
        body
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_drawn_here_shows_something() {
        let whole = |body: String| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDE} {HIGH}">{body}</svg>"#
            )
        };
        let bodies = (0..3)
            .map(|variant| mushrooms_svg(variant as f32))
            .chain([lantern_svg([0x666666, 0x444444, 0x888888])]);
        for body in bodies {
            let image = crate::art::raster(&whole(body), 112).expect("drawn");
            assert!(image.as_raw().iter().any(|byte| *byte != 0));
        }
    }
}
