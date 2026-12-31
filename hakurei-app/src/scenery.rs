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

pub fn mushrooms(region: &'static str, variant: u32, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    let body = || mushrooms_svg(variant as f32);
    diorama::sprite(region, "mushrooms", variant, HIGH as u32, finish, || {
        let body = body();
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDE} {HIGH}">{body}</svg>"#
        )
    })
}

/// The banner of a side: 0 for the magicians, whose sign is a star, and 1 for the
/// mountain, whose sign is a peak.
pub fn banner(region: &'static str, side: u32, color: u32, blur: u8) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    diorama::sprite(region, "banner", side, HIGH as u32, finish, || {
        let body = banner_svg(side, color);
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDE} {HIGH}">{body}</svg>"#
        )
    })
}

fn banner_svg(side: u32, color: u32) -> String {
    let mut out = path("M22 26 L24.5 26 L24.5 95 L22 95 Z", 0x4a3426);
    out += &path("M21 29 L43 29 L43 31 L21 31 Z", 0x5d4331);
    out += &path("M25 31 L42 31 L42 76 Q37 79 33.5 76 Q29 73 25 76 Z", color);
    // The fold, and the hem.
    out += &path("M25 31 L28 31 L28 74.5 L25 76 Z", mix(color, 0x000000, 28));
    out += &path("M25 34 L42 34 L42 36 L25 36 Z", 0xf4ead6);
    out += &match side {
        0 => path(
            "M34 42 L36 48.5 L41 50 L36 52 L34 59 L32 52 L27.5 50 L32 48.5 Z",
            0xf4ead6,
        ),
        _ => path("M27.5 58 L34 43 L40.5 58 L37 58 L34 51 L31 58 Z", 0xf4ead6),
    };
    out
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
        let banners = (0..2).map(|side| banner_svg(side, 0x2f8f5b));
        let bodies = (0..3).map(|variant| mushrooms_svg(variant as f32));
        let bodies = bodies.chain(banners);
        for body in bodies {
            let image = crate::art::raster(&whole(body), 112).expect("drawn");
            assert!(image.as_raw().iter().any(|byte| *byte != 0));
        }
    }
}
