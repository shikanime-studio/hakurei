//! Pixel art in a lit scene with depth: every picture of the land becomes pixel
//! art with light from one side, what is far or very near is out of focus, and
//! light, haze and motes lie over all of it.
//!
//! gpui has no shaders and no blur of its own. So blurred pictures are made
//! once and kept, and light is a picture that is painted over the others.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{Bounds, Corners, Pixels, RenderImage, Window, point, px, size};
use image::{Rgba, RgbaImage};

use crate::danmaku::noise;
use crate::scenery::mix;
use crate::{art, danmaku};

/// Empty pixels around a picture, for its blur to run into.
pub const PAD: u32 = 7;
/// Pixels drawn for one pixel of the art, so that its edges stay sharp when the
/// window is not an exact multiple of it.
const ENLARGED: u32 = 4;

/// The light and the air of a region.
#[derive(Clone, Copy)]
pub struct Mood {
    /// The colour of the light, and how strong it is of 100.
    pub sun: u32,
    pub strength: u32,
    pub shade: u32,
    pub mote: Mote,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mote {
    /// Falls and turns.
    Petal(u32),
    /// Rises slowly, and comes and goes.
    Spark(u32),
}

pub fn mood(region: &str) -> Mood {
    let (sun, strength, shade, mote) = match region {
        "hakurei_shrine" => (0xffb765, 62, 0x1b1238, Mote::Petal(0xf6b9cb)),
        "human_village" => (0xffc27a, 58, 0x1d1836, Mote::Spark(0xffd9a0)),
        "forest_of_magic" => (0x9fe3c4, 46, 0x071a22, Mote::Spark(0xc9ff9e)),
        "misty_lake" => (0xbfe4ff, 52, 0x0c1c38, Mote::Spark(0xe6f6ff)),
        "scarlet_devil_mansion" => (0xff7a6b, 46, 0x1c0718, Mote::Spark(0xff9a86)),
        "youkai_mountain" => (0xffa04f, 62, 0x20122a, Mote::Petal(0xe2703a)),
        "bamboo_forest" => (0xd6f0a0, 50, 0x0a1f1e, Mote::Spark(0xdcffb0)),
        "netherworld" => (0xdcc4ff, 52, 0x141433, Mote::Petal(0xffd0e4)),
        "former_hell" => (0xff7a30, 58, 0x1c0a10, Mote::Spark(0xffa050)),
        _ => (0xf0b080, 50, 0x1a1428, Mote::Spark(0xf6d0b0)),
    };
    Mood {
        sun,
        strength,
        shade,
        mote,
    }
}

/// How a picture is finished.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Finish {
    /// Leaves have light and dark clumps.
    pub leafy: bool,
    /// Without light from the side, such as for the ground.
    pub flat: bool,
    /// Lets show what is behind it.
    pub faint: bool,
    /// How far out of focus: 0 is sharp, 2 is the most.
    pub blur: u8,
}

type Key = (&'static str, &'static str, u32, Finish);

thread_local! {
    static MADE: RefCell<HashMap<Key, Option<Arc<RenderImage>>>> = RefCell::default();
    static START: Instant = Instant::now();
}

/// Seconds since the client started.
pub fn clock() -> f32 {
    START.with(|start| start.elapsed().as_secs_f32())
}

fn keep(key: Key, make: impl FnOnce() -> Option<RgbaImage>) -> Option<Arc<RenderImage>> {
    MADE.with_borrow_mut(|made| {
        made.entry(key)
            .or_insert_with(|| {
                let image = make()?;
                Some(Arc::new(RenderImage::new(vec![image::Frame::new(image)])))
            })
            .clone()
    })
}

/// `svg` as pixel art `high` pixels tall, lit by the light of `region`. The
/// picture has [`PAD`] empty pixels on every side.
pub fn sprite(
    region: &'static str,
    name: &'static str,
    variant: u32,
    high: u32,
    finish: Finish,
    svg: impl FnOnce() -> String,
) -> Option<Arc<RenderImage>> {
    keep((region, name, variant, finish), || {
        const FINE: u32 = 4;
        let fine = art::raster(&svg(), high * FINE)?;
        let pixels = shrink(&fine, FINE, finish.flat);
        let mut pixels = match finish.flat {
            true => pixels,
            false => light(&pixels, mood(region), finish.leafy),
        };
        if finish.faint {
            pixels.pixels_mut().for_each(|p| p.0[3] /= 3);
        }
        Some(match finish.blur {
            0 => enlarge(&pixels),
            blur => soften(&pixels, 0.55 + f32::from(blur) * 0.75),
        })
    })
}

/// A picture that has [`PAD`] empty pixels on every side and its light already.
pub fn made(
    region: &'static str,
    name: &'static str,
    variant: u32,
    finish: Finish,
    picture: impl FnOnce() -> Option<RgbaImage>,
) -> Option<Arc<RenderImage>> {
    keep((region, name, variant, finish), || {
        let pixels = picture()?;
        Some(match finish.blur {
            0 => enlarge(&pixels),
            blur => soften(&pixels, 0.55 + f32::from(blur) * 0.75),
        })
    })
}

/// A finished picture of a person, in the light of `region`, with [`PAD`] empty
/// pixels on every side.
pub fn person(
    region: &'static str,
    name: &'static str,
    variant: u32,
    blur: u8,
    picture: impl FnOnce() -> Option<RgbaImage>,
) -> Option<Arc<RenderImage>> {
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    made(region, name, variant, finish, || {
        let picture = picture()?;
        let mood = mood(region);
        let (wide, high) = picture.dimensions();
        let mut out = RgbaImage::new(wide + PAD * 2, high + PAD * 2);
        for (x, y, p) in picture.enumerate_pixels().filter(|(.., p)| p.0[3] > 0) {
            let [b, g, r, a] = p.0;
            // Their own light is painted in, so the air only colours it: bright
            // parts by the sun, and dark ones by the shade.
            let bright = (u32::from(r) + u32::from(g) + u32::from(b)) / 3;
            let color = u32::from_be_bytes([0, r, g, b]);
            let color = mix(color, mood.sun, (bright * mood.strength / 900).min(18));
            let color = mix(color, mood.shade, (255 - bright) / 24);
            let [_, r, g, b] = color.to_be_bytes();
            out.put_pixel(x + PAD, y + PAD, Rgba([b, g, r, a]));
        }
        Some(out)
    })
}

/// One pixel for each `by` by `by`, and [`PAD`] around them. A pixel is there or
/// not, as in pixel art, unless `soft`.
fn shrink(fine: &RgbaImage, by: u32, soft: bool) -> RgbaImage {
    let (wide, high) = (fine.width() / by, fine.height() / by);
    let mut out = RgbaImage::new(wide + PAD * 2, high + PAD * 2);
    for y in 0..high {
        for x in 0..wide {
            let mut sum = [0u32; 4];
            for (dx, dy) in (0..by * by).map(|i| (i % by, i / by)) {
                let [b, g, r, a] = fine.get_pixel(x * by + dx, y * by + dy).0.map(u32::from);
                sum = [sum[0] + b * a, sum[1] + g * a, sum[2] + r * a, sum[3] + a];
            }
            let cover = sum[3] / (by * by);
            if cover < if soft { 8 } else { 105 } {
                continue;
            }
            let of = |i: usize| (sum[i] / sum[3]) as u8;
            let alpha = if soft { cover as u8 } else { 255 };
            out.put_pixel(x + PAD, y + PAD, Rgba([of(0), of(1), of(2), alpha]));
        }
    }
    out
}

/// Light from the upper left in a few steps, a bright rim on that side and a
/// dark one on the other.
fn light(flat: &RgbaImage, mood: Mood, leafy: bool) -> RgbaImage {
    const BAYER: [[f32; 2]; 2] = [[-0.375, 0.125], [0.375, -0.125]];
    let solid = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && (x as u32) < flat.width()
            && (y as u32) < flat.height()
            && flat.get_pixel(x as u32, y as u32).0[3] > 0
    };
    let (wide, high) = (flat.width() as f32, flat.height() as f32);
    RgbaImage::from_fn(flat.width(), flat.height(), |px, py| {
        let pixel = flat.get_pixel(px, py);
        let [b, g, r, a] = pixel.0;
        if a == 0 {
            return *pixel;
        }
        let (x, y) = (px as i32, py as i32);
        let mut lit = 0.62 - 0.75 * (px as f32 / wide) - 0.45 * (py as f32 / high);
        if leafy {
            let clump = noise(px / 3 + (py / 2) * 97, 5) - 0.5;
            let leaf = noise(px + py * 211, 9) - 0.5;
            lit += clump * 0.55 + leaf * 0.28;
        }
        // Three steps to each side of the plain colour.
        let step = 0.16;
        let dither = BAYER[py as usize % 2][px as usize % 2] * 0.7;
        lit = ((lit / step + dither).round() * step).clamp(-0.64, 0.64);
        if !solid(x + 1, y) || !solid(x, y + 1) {
            lit = -0.62;
        } else if !solid(x - 1, y) || !solid(x, y - 1) {
            lit = 0.72;
        }
        let color = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
        let glow = u32::from(r) + u32::from(g) > 420 && b < 170 && r > 235;
        let color = if glow {
            // Lit from inside.
            color
        } else if lit > 0.0 {
            mix(color, mood.sun, (lit * mood.strength as f32) as u32)
        } else {
            mix(color, mood.shade, (-lit * 78.0) as u32)
        };
        let [_, r, g, b] = color.to_be_bytes();
        Rgba([b, g, r, a])
    })
}

fn enlarge(image: &RgbaImage) -> RgbaImage {
    image::imageops::resize(
        image,
        image.width() * ENLARGED,
        image.height() * ENLARGED,
        image::imageops::FilterType::Nearest,
    )
}

fn soften(image: &RgbaImage, by: f32) -> RgbaImage {
    let mut image = image.clone();
    // Colours count as much as they cover, or the empty pixels would darken it.
    for p in image.pixels_mut() {
        let a = u32::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = (u32::from(*c) * a / 255) as u8;
        }
    }
    let mut image = image::imageops::blur(&image, by);
    for p in image.pixels_mut() {
        let a = u32::from(p.0[3]).max(1);
        for c in &mut p.0[..3] {
            *c = (u32::from(*c) * 255 / a).min(255) as u8;
        }
    }
    image
}

/// How far out of focus something is at this height of the window: the far land
/// at the top and the near land at the bottom.
pub fn blur_at(y: f32, bounds: Bounds<Pixels>) -> u8 {
    let t = (y - f32::from(bounds.origin.y)) / f32::from(bounds.size.height);
    match t {
        t if !(0.12..0.98).contains(&t) => 2,
        t if !(0.24..0.88).contains(&t) => 1,
        _ => 0,
    }
}

/// The colour and the strength of a shadow in the middle.
pub const SHADOW: u32 = 0x0503_0f90;

/// A round light of `color` that fades to nothing.
pub fn glow(color: u32) -> Option<Arc<RenderImage>> {
    glow_of(color << 8 | 0xff)
}

/// A round light of a colour and how much of it covers the middle.
pub fn glow_of(color: u32) -> Option<Arc<RenderImage>> {
    const SIDE: u32 = 96;
    let finish = Finish::default();
    keep(("", "glow", color, finish), || {
        let [r, g, b, most] = color.to_be_bytes();
        Some(RgbaImage::from_fn(SIDE, SIDE, |x, y| {
            let at = |v: u32| (v as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
            let far = at(x).hypot(at(y)).min(1.0);
            Rgba([b, g, r, ((1.0 - far).powi(2) * f32::from(most)) as u8])
        }))
    })
}

/// Paint `image` with its middle at `x`, `y`.
pub fn paint_at(
    window: &mut Window,
    image: Option<Arc<RenderImage>>,
    (x, y): (f32, f32),
    (wide, high): (f32, f32),
) {
    let Some(image) = image else { return };
    let corner = point(px(x - wide / 2.0), px(y - high / 2.0));
    let bounds = Bounds::new(corner, size(px(wide), px(high)));
    let _ = window.paint_image(bounds, Corners::default(), image, 0, false);
}

/// The light over a whole scene: a low sun with its rays from the upper left,
/// haze where the land is far, and darkness in the corners.
pub fn atmosphere(region: &'static str, bounds: Bounds<Pixels>, window: &mut Window) {
    const WIDE: u32 = 256;
    const HIGH: u32 = 144;
    let made = keep((region, "air", 0, Finish::default()), || {
        let mood = mood(region);
        let power = mood.strength as f32 / 100.0;
        Some(RgbaImage::from_fn(WIDE, HIGH, |px, py| {
            let (x, y) = (
                (px as f32 + 0.5) / WIDE as f32,
                (py as f32 + 0.5) / HIGH as f32,
            );
            // From the window's upper left corner, a little outside of it.
            let (dx, dy) = ((x + 0.06) * 1.78, y + 0.16);
            let far = dx.hypot(dy);
            let angle = dy.atan2(dx);
            let ray = (angle * 17.0).sin() * 0.5 + (angle * 41.0 + 1.3).sin() * 0.3;
            let ray = ray.max(0.0) * (1.0 - far / 1.75).max(0.0);
            let sun = (1.0 - far / 1.5).max(0.0).powi(2);
            let sun = (sun * 0.6 + ray * 0.62) * power;
            let haze = (0.3 - y).max(0.0) / 0.3 * 0.42 * power;
            let (cx, cy) = (x - 0.46, y - 0.46);
            let corner = ((cx * cx + cy * cy) * 2.0 - 0.13).clamp(0.0, 1.0);
            let dark = corner * 1.15 * (1.0 - sun);
            let light = (sun + haze).min(0.8);
            let alpha = light + dark * (1.0 - light);
            // Dither, or the slow change shows as bands.
            let grain = (noise(px + py * WIDE, 3) - 0.5) / 160.0;
            let part = (light / alpha.max(0.001) * 100.0) as u32;
            let [_, r, g, b] = mix(mood.shade, mood.sun, part.min(100)).to_be_bytes();
            Rgba([b, g, r, ((alpha + grain).clamp(0.0, 0.86) * 255.0) as u8])
        }))
    });
    if let Some(image) = made {
        let _ = window.paint_image(bounds, Corners::default(), image, 0, false);
    }
}

/// What floats in the air. Some of it is so near that it is only a soft disc.
pub fn motes(region: &str, bounds: Bounds<Pixels>, window: &mut Window) {
    const COUNT: u32 = 46;
    let t = clock();
    let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (wide, high) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let unit = high / 720.0;
    let mote = mood(region).mote;
    for i in 0..COUNT {
        let near = noise(i, 4);
        let pace = 0.012 + near * 0.03;
        let sway = (t * (0.3 + noise(i, 6) * 0.5) + i as f32).sin();
        let along = (noise(i, 2) + t * pace).fract();
        match mote {
            Mote::Petal(color) => {
                let x = (noise(i, 1) + along * 0.35 + sway * 0.012).fract();
                let at = (left + x * wide, top + (along * 1.1 - 0.05) * high);
                if near > 0.86 {
                    let side = 34.0 * unit;
                    paint_at(window, glow(mix(color, 0xffffff, 30)), at, (side, side));
                    continue;
                }
                let style = danmaku::Style {
                    shape: danmaku::Shape::Petal,
                    color,
                };
                let radius = (2.4 + near * 3.6) * unit;
                let turn = t * (0.5 + near) + i as f32;
                danmaku::bullet(window, style, point(px(at.0), px(at.1)), radius, turn, 0.9);
            }
            Mote::Spark(color) => {
                let x = noise(i, 1) + sway * 0.02;
                let at = (left + x * wide, top + (1.0 - along) * high);
                // It fades in and out by size, because a picture has no opacity.
                let breath = ((t * (0.6 + near)) + i as f32 * 2.0).sin() * 0.5 + 0.5;
                let side = (7.0 + near * 20.0) * breath * unit;
                if side > 2.0 {
                    paint_at(window, glow(color), at, (side, side));
                    let core = side * 0.22;
                    paint_at(window, glow(0xffffff), at, (core * 2.0, core * 2.0));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_art_has_hard_edges_and_its_blur_has_none() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4" fill="#40a040"/></svg>"##;
        let pixels = shrink(&art::raster(svg, 40).unwrap(), 4, false);
        assert_eq!(pixels.dimensions(), (10 + PAD * 2, 10 + PAD * 2));
        assert!(pixels.pixels().all(|p| matches!(p.0[3], 0 | 255)));
        let soft = soften(&pixels, 2.0);
        assert!(soft.pixels().any(|p| (1..255).contains(&p.0[3])));
        assert_eq!(soft.get_pixel(0, 0).0[3], 0, "the blur fits in the picture");
    }
}
