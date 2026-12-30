//! Danmaku drawn on a gpui canvas. A caster is told apart by the shape of the
//! bullets as well as by their colour.

use std::f32::consts::TAU;
use std::time::Duration;

use crate::diorama;
use gpui::{
    Animation, AnimationExt, Bounds, IntoElement, ParentElement, PathBuilder, Pixels, Point,
    Styled, Window, canvas, div, point, px, rgba,
};
use hakurei_content::{KOMACHI, MEILING, MOMIJI, NITORI, PARSEE, YOUMU, YUUGI, YUYUKO, catalog};
use hakurei_core::world::character::{CIRNO, ClassId, MARISA, REIMU, REMILIA};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Amulet,
    Star,
    Shard,
    Bat,
    /// A round head with a tail.
    Drop,
    Blade,
    Butterfly,
    Orb,
    Petal,
    /// A tongue of fire.
    Flame,
    /// Round in front and flat behind, as from a gun.
    Round,
    /// Four leaves, for luck.
    Clover,
    /// A cut stone.
    Jewel,
    Arrow,
}

/// Bullets of one caster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub shape: Shape,
    pub color: u32,
}

pub fn style(class: ClassId) -> Style {
    let (shape, color) = match class {
        REIMU => (Shape::Amulet, 0xe23b36),
        MARISA => (Shape::Star, 0xf2b632),
        CIRNO => (Shape::Shard, 0x3f9ee0),
        REMILIA => (Shape::Bat, 0xb3203f),
        MEILING => (Shape::Drop, 0xf08a2c),
        YOUMU => (Shape::Blade, 0x4fae86),
        YUYUKO => (Shape::Butterfly, 0xe98bb8),
        MOMIJI => (Shape::Blade, 0x8c94a6),
        NITORI => (Shape::Drop, 0x2f86c8),
        YUUGI => (Shape::Orb, 0xe0662f),
        PARSEE => (Shape::Petal, 0x3fa85a),
        KOMACHI => (Shape::Orb, 0xd0a23a),
        _ => match catalog().character(class) {
            Some(c) => (named(c.bullet).unwrap_or(Shape::Orb), c.color),
            None => (Shape::Orb, 0x9a5fd0),
        },
    };
    Style { shape, color }
}

/// The shape that a content pack calls by this name.
fn named(bullet: &str) -> Option<Shape> {
    Some(match bullet {
        "amulet" => Shape::Amulet,
        "star" => Shape::Star,
        "shard" => Shape::Shard,
        "bat" => Shape::Bat,
        "drop" => Shape::Drop,
        "blade" => Shape::Blade,
        "butterfly" => Shape::Butterfly,
        "orb" => Shape::Orb,
        "petal" => Shape::Petal,
        "flame" => Shape::Flame,
        "round" => Shape::Round,
        "clover" => Shape::Clover,
        "jewel" => Shape::Jewel,
        "arrow" => Shape::Arrow,
        _ => return None,
    })
}

/// Outline points around the origin, for a bullet one unit in radius that
/// flies towards +x.
fn outline(shape: Shape) -> Vec<(f32, f32)> {
    match shape {
        Shape::Amulet => vec![(1.0, 0.62), (-1.0, 0.62), (-1.0, -0.62), (1.0, -0.62)],
        Shape::Star => (0..10)
            .map(|i| {
                let r = if i % 2 == 0 { 1.05 } else { 0.48 };
                let a = i as f32 * TAU / 10.0;
                (r * a.cos(), r * a.sin())
            })
            .collect(),
        Shape::Shard => vec![(1.35, 0.0), (0.1, 0.5), (-0.95, 0.0), (0.1, -0.5)],
        Shape::Bat => vec![
            (0.7, 0.0),
            (0.25, 0.3),
            (0.45, 1.2),
            (-0.2, 0.85),
            (-0.35, 0.35),
            (-0.7, 0.0),
            (-0.35, -0.35),
            (-0.2, -0.85),
            (0.45, -1.2),
            (0.25, -0.3),
        ],
        Shape::Drop => vec![
            (0.95, 0.0),
            (0.7, 0.5),
            (0.15, 0.68),
            (-0.4, 0.42),
            (-1.4, 0.0),
            (-0.4, -0.42),
            (0.15, -0.68),
            (0.7, -0.5),
        ],
        // A crescent, as a sword leaves in the air.
        Shape::Blade => vec![
            (0.75, 0.0),
            (0.5, 0.75),
            (-0.35, 1.5),
            (0.0, 0.7),
            (0.12, 0.0),
            (0.0, -0.7),
            (-0.35, -1.5),
            (0.5, -0.75),
        ],
        Shape::Butterfly => vec![
            (0.75, 0.0),
            (0.45, 0.2),
            (0.95, 1.1),
            (0.25, 1.2),
            (-0.05, 0.6),
            (-0.75, 0.95),
            (-0.85, 0.4),
            (-0.4, 0.0),
            (-0.85, -0.4),
            (-0.75, -0.95),
            (-0.05, -0.6),
            (0.25, -1.2),
            (0.95, -1.1),
            (0.45, -0.2),
        ],
        Shape::Orb => (0..14).map(|i| (i as f32 * TAU / 14.0).sin_cos()).collect(),
        Shape::Petal => vec![
            (1.0, 0.0),
            (0.5, 0.42),
            (-0.3, 0.5),
            (-0.9, 0.18),
            (-0.7, 0.0),
            (-0.9, -0.18),
            (-0.3, -0.5),
            (0.5, -0.42),
        ],
        Shape::Flame => vec![
            (0.95, 0.0),
            (0.6, 0.6),
            (-0.1, 0.72),
            (-1.1, 0.95),
            (-0.6, 0.35),
            (-1.6, 0.0),
            (-0.6, -0.35),
            (-1.1, -0.95),
            (-0.1, -0.72),
            (0.6, -0.6),
        ],
        Shape::Round => vec![
            (1.35, 0.0),
            (1.15, 0.32),
            (0.7, 0.48),
            (-1.0, 0.48),
            (-1.0, -0.48),
            (0.7, -0.48),
            (1.15, -0.32),
        ],
        Shape::Clover => (0..32)
            .map(|i| {
                let a = i as f32 * TAU / 32.0;
                let r = 0.42 + 0.72 * (a * 2.0).sin().abs().sqrt();
                (r * a.cos(), r * a.sin())
            })
            .collect(),
        Shape::Jewel => vec![
            (1.1, 0.0),
            (0.5, 0.85),
            (-0.5, 0.85),
            (-1.1, 0.0),
            (-0.5, -0.85),
            (0.5, -0.85),
        ],
        Shape::Arrow => vec![
            (1.6, 0.0),
            (0.45, 0.7),
            (0.45, 0.2),
            (-1.0, 0.2),
            (-1.5, 0.6),
            (-1.2, 0.0),
            (-1.5, -0.6),
            (-1.0, -0.2),
            (0.45, -0.2),
            (0.45, -0.7),
        ],
    }
}

fn fill(window: &mut Window, shape: Shape, at: Point<Pixels>, radius: f32, angle: f32, color: u32) {
    let (sin, cos) = angle.sin_cos();
    let points: Vec<_> = outline(shape)
        .into_iter()
        .map(|(x, y)| {
            at + point(
                px((x * cos - y * sin) * radius),
                px((x * sin + y * cos) * radius),
            )
        })
        .collect();
    let mut path = PathBuilder::fill();
    path.add_polygon(&points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, rgba(color));
    }
}

fn alpha(color: u32, opacity: f32) -> u32 {
    color << 8 | (opacity.clamp(0.0, 1.0) * 255.0) as u32
}

/// One bullet: a coloured rim around a white core.
pub fn bullet(
    window: &mut Window,
    style: Style,
    at: Point<Pixels>,
    radius: f32,
    angle: f32,
    opacity: f32,
) {
    fill(
        window,
        style.shape,
        at,
        radius,
        angle,
        alpha(style.color, opacity),
    );
    fill(
        window,
        style.shape,
        at,
        radius * 0.55,
        angle,
        alpha(0xffffff, opacity * 0.92),
    );
}

/// How long a volley flies, bursts and fades.
pub const FLIGHT: f32 = 0.45;
pub const VOLLEY: Duration = Duration::from_millis(1100);

/// A spell going off, `age` seconds after its cast: bullets fan out from the
/// caster, close in on each target cell and burst there.
pub fn volley(
    window: &mut Window,
    style: Style,
    from: Point<Pixels>,
    targets: &[Point<Pixels>],
    size: f32,
    age: f32,
) {
    let count = if targets.len() > 1 { 7 } else { 11 };
    // Bullets are lights: each has a halo, and the burst lights up its cell.
    let halo = |window: &mut Window, at: Point<Pixels>, side: f32, strength: u32| {
        let image = diorama::glow_of(style.color << 8 | strength);
        diorama::paint_at(window, image, (at.x.into(), at.y.into()), (side, side));
    };
    for (n, to) in targets.iter().enumerate() {
        let (dx, dy) = (f32::from(to.x - from.x), f32::from(to.y - from.y));
        if age < FLIGHT {
            for i in 0..count {
                let spread = (i as f32 / (count - 1) as f32 - 0.5) * 2.0;
                // The middle leads, so the curtain flies as an arrowhead.
                let t = (age / FLIGHT * 1.4 - spread.abs() * 0.4).clamp(0.0, 1.0);
                // Out to the side and back: a curtain, not a line.
                let bow = spread * (t * TAU / 2.0).sin() * size * 1.9;
                let len = dx.hypot(dy).max(1.0);
                let at = from + point(px(dx * t - dy / len * bow), px(dy * t + dx / len * bow));
                halo(window, at, size * 1.0, 0x48);
                bullet(window, style, at, size * 0.2, dy.atan2(dx), 1.0);
            }
        } else {
            let t = (age - FLIGHT) / (VOLLEY.as_secs_f32() - FLIGHT);
            if t >= 1.0 {
                continue;
            }
            let ease = 1.0 - (1.0 - t).powi(3);
            // In a few steps, because every strength is a picture of its own.
            let flash = ((1.0 - t) * 6.0).ceil() as u32 * 0x24;
            halo(window, *to, size * (2.0 + ease * 2.4), flash.min(0xff));
            for ring in 0..2 {
                let radius = size * (0.25 + ease * (0.55 + ring as f32 * 0.45));
                for i in 0..10 {
                    let a = (i as f32 + ring as f32 * 0.5 + n as f32 * 0.3) * TAU / 10.0 + ease;
                    // Flattened like the board it bursts on.
                    let at = *to + point(px(a.cos() * radius), px(a.sin() * radius * 0.6));
                    bullet(window, style, at, size * 0.13, a, 1.0 - t * t);
                }
            }
        }
    }
}

/// A slow wheel of bullets around the middle of the parent, which must be
/// `relative`: a character's emblem.
pub fn wheel(id: &'static str, style: Style, radius: f32) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .with_animation(
            id,
            Animation::new(Duration::from_secs(48)).repeat(),
            move |el, t| {
                el.child(layer(move |bounds, window| {
                    let middle = bounds.center();
                    for (ring, count, turn, size) in [(1.0, 24, 1.0, 9.0), (0.8, 16, -1.0, 7.0)] {
                        for i in 0..count {
                            let a = (i as f32 / count as f32 + t * turn) * TAU;
                            let r = radius * ring;
                            let at = middle + point(px(a.cos() * r), px(a.sin() * r));
                            bullet(window, style, at, size, a, 0.85);
                        }
                    }
                }))
            },
        )
}

/// A canvas over the whole parent.
pub fn layer(paint: impl FnOnce(Bounds<Pixels>, &mut Window) + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| paint(bounds, window),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A fixed pseudo-random number in 0..1 for item `i`.
pub fn noise(i: u32, salt: u32) -> f32 {
    let n = i
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(salt.wrapping_mul(0x85eb_ca77));
    let n = (n ^ (n >> 15)).wrapping_mul(0xc2b2_ae3d);
    ((n ^ (n >> 13)) & 0xffff) as f32 / 65536.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casters_differ_in_shape_and_not_only_in_colour() {
        let mut shapes = [REIMU, MARISA, CIRNO, REMILIA]
            .map(|c| style(c).shape)
            .to_vec();
        for character in catalog().characters() {
            shapes.push(named(character.bullet).expect(character.name));
        }
        for (i, a) in shapes.iter().enumerate() {
            assert!(shapes[i + 1..].iter().all(|b| a != b), "{a:?} used twice");
        }
    }

    #[test]
    fn noise_stays_in_range() {
        assert!((0..500).all(|i| (0.0..1.0).contains(&noise(i, 3))));
    }
}
