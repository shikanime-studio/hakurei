//! A lit scene with depth: every picture of the land has light from one side,
//! what is far or very near is out of focus, and light, haze and motes lie over
//! all of it.
//!
//! gpui has no shaders and no blur of its own. So blurred pictures are made
//! once and kept, and light is a picture that is painted over the others.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{Bounds, Corners, Pixels, RenderImage, Window, point, px, size};
use image::{Rgba, RgbaImage};

use hakurei_content::{INCIDENTS, Incident};

use crate::danmaku::noise;
use crate::scenery::mix;
use crate::{art, danmaku};

/// Pixels of a picture for each map unit along a side.
pub const FINE: u32 = 2;
/// Empty map units around a picture, for its blur to run into.
pub const PAD: u32 = 7;
/// The same in pixels.
pub const MARGIN: u32 = PAD * FINE;

/// How large a picture is in the land, in map units, and how much is empty
/// around that.
#[derive(Clone, Copy)]
pub struct Extent {
    pub wide: f32,
    pub high: f32,
    pub pad: f32,
}

impl From<(f32, f32)> for Extent {
    fn from((wide, high): (f32, f32)) -> Self {
        let pad = PAD as f32;
        Self { wide, high, pad }
    }
}

impl Extent {
    /// The same picture, but `by` times as large.
    pub fn scaled(self, by: f32) -> Self {
        Self {
            wide: self.wide * by,
            high: self.high * by,
            pad: self.pad * by,
        }
    }

    /// Its size with what is empty around it.
    pub fn whole(self) -> (f32, f32) {
        (self.wide + self.pad * 2.0, self.high + self.pad * 2.0)
    }
}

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

/// The pictures are made for the evening. By day each colour is lighter, as in
/// the website's pictures of the same places: a curve that lifts the dark parts
/// most, and a little of the light of the region.
pub fn by_day(color: [f32; 3], sun: u32) -> [f32; 3] {
    if crate::theme::is_dark() {
        return color;
    }
    let [_, r, g, b] = sun.to_be_bytes();
    let sun = [r, g, b].map(f32::from);
    std::array::from_fn(|i| {
        // The light of the evening is strong in colour, and that of the day is not.
        let sun = (sun[i] * 0.35 + 255.0 * 0.65) / 255.0;
        let lit = (color[i] / 255.0 / 0.82).clamp(0.0, 1.0).powf(0.66);
        ((lit * 0.86 + 0.10 * sun) * (0.45 + 0.55 * sun) * 1.05).min(1.0) * 255.0
    })
}

/// A colour of the evening as it is now.
pub fn in_this_light(color: u32, sun: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let [r, g, b] = by_day([r, g, b].map(f32::from), sun).map(|v| v as u8);
    u32::from_be_bytes([0, r, g, b])
}

fn picture_by_day(mut image: RgbaImage, region: &str) -> RgbaImage {
    if !crate::theme::is_dark() {
        let sun = mood(region).sun;
        for p in image.pixels_mut().filter(|p| p.0[3] > 0) {
            let [b, g, r, a] = p.0;
            let [r, g, b] = by_day([r, g, b].map(f32::from), sun).map(|v| v as u8);
            p.0 = [b, g, r, a];
        }
    }
    image
}

thread_local! {
    static SKY: std::cell::Cell<Option<&'static Incident>> = const { std::cell::Cell::new(None) };
}

/// Let an incident colour the light and the air of every region. What stands
/// there keeps its own light, or all of its pictures would be made again.
pub fn set_sky(incident: Option<&'static Incident>) {
    SKY.set(incident);
}

/// The mood of a region under the sky as it is now.
fn air(region: &str) -> Mood {
    let own = mood(region);
    let Some(incident) = SKY.get() else {
        return own;
    };
    Mood {
        sun: mix(incident.sun, own.sun, 15),
        strength: own.strength.max(74),
        shade: mix(incident.shade, own.shade, 20),
        mote: match incident.falls {
            true => Mote::Petal(incident.mote),
            false => Mote::Spark(incident.mote),
        },
    }
}

/// How a picture is finished.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Finish {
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
    static STILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Let nothing sway, fall or flicker.
pub fn set_still(still: bool) {
    STILL.set(still);
}

pub fn is_still() -> bool {
    STILL.get()
}

/// Forget every picture, because the light has changed.
pub fn forget() {
    MADE.with_borrow_mut(HashMap::clear);
}

/// Seconds since the client started.
pub fn clock() -> f32 {
    if is_still() {
        return 0.0;
    }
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

/// `svg` painted `high` map units tall, in the light of `region`. The picture has
/// [`PAD`] empty units on every side.
pub fn sprite(
    region: &'static str,
    name: &'static str,
    variant: u32,
    high: u32,
    finish: Finish,
    svg: impl FnOnce() -> String,
) -> Option<Arc<RenderImage>> {
    keep((region, name, variant, finish), || {
        let drawn = art::raster(&svg(), high * FINE)?;
        let (wide, high) = drawn.dimensions();
        let mut pixels = RgbaImage::new(wide + MARGIN * 2, high + MARGIN * 2);
        image::imageops::replace(&mut pixels, &drawn, MARGIN.into(), MARGIN.into());
        if !finish.flat {
            pixels = light(&pixels, mood(region));
        }
        pixels = picture_by_day(pixels, region);
        if finish.faint {
            pixels.pixels_mut().for_each(|p| p.0[3] /= 3);
        }
        Some(focus(pixels, finish.blur))
    })
}

/// A picture that has [`MARGIN`] empty pixels on every side and its light already.
pub fn made(
    region: &'static str,
    name: &'static str,
    variant: u32,
    finish: Finish,
    picture: impl FnOnce() -> Option<RgbaImage>,
) -> Option<Arc<RenderImage>> {
    keep((region, name, variant, finish), || {
        let pixels = picture_by_day(picture()?, region);
        Some(focus(pixels, finish.blur))
    })
}

/// A finished picture of a person, in the light of `region`, with [`MARGIN`]
/// empty pixels on every side.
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
        let mut out = RgbaImage::new(wide + MARGIN * 2, high + MARGIN * 2);
        for (x, y, p) in picture.enumerate_pixels().filter(|(.., p)| p.0[3] > 0) {
            let [b, g, r, a] = p.0;
            // Their own light is painted in, so the air only colours it: bright
            // parts by the sun, and dark ones by the shade.
            let bright = (u32::from(r) + u32::from(g) + u32::from(b)) / 3;
            let color = u32::from_be_bytes([0, r, g, b]);
            let color = mix(color, mood.sun, (bright * mood.strength / 900).min(18));
            let color = mix(color, mood.shade, (255 - bright) / 24);
            let [_, r, g, b] = color.to_be_bytes();
            out.put_pixel(x + MARGIN, y + MARGIN, Rgba([b, g, r, a]));
        }
        Some(out)
    })
}

/// Light from the upper left that fades over the picture, a bright rim on that
/// side and a dark one on the other.
fn light(flat: &RgbaImage, mood: Mood) -> RgbaImage {
    let cover = |x: i32, y: i32| match flat.get_pixel_checked(x as u32, y as u32) {
        Some(p) => f32::from(p.0[3]) / 255.0,
        None => 0.0,
    };
    let (wide, high) = (flat.width() as f32, flat.height() as f32);
    RgbaImage::from_fn(flat.width(), flat.height(), |px, py| {
        let pixel = flat.get_pixel(px, py);
        let [b, g, r, a] = pixel.0;
        if a == 0 {
            return *pixel;
        }
        let (x, y) = (px as i32, py as i32);
        // How much of the space beside it is empty, on the lit side and behind.
        let open = |by: i32| 1.0 - (cover(x + by, y) + cover(x, y + by)) / 2.0;
        let lit = 0.50 - 0.60 * (px as f32 / wide) - 0.38 * (py as f32 / high);
        let lit = lit + 0.5 * open(-2) - 0.5 * open(2);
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

/// Bring a picture as far out of focus as `blur` says.
fn focus(image: RgbaImage, blur: u8) -> RgbaImage {
    match blur {
        0 => image,
        // Twice as many pixels would show nothing more.
        _ => {
            let (wide, high) = (image.width() / FINE, image.height() / FINE);
            let sharp = soften(&image, 1.0);
            let small = image::imageops::thumbnail(&sharp, wide, high);
            soften(&small, 0.35 + f32::from(blur) * 0.75)
        }
    }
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

/// Where a point one unit above the ground throws its shadow: away from the sun,
/// which stands on the upper left.
const THROWN: (f32, f32) = (0.62, 0.36);
/// The darkest part of a thrown shadow, of 255.
const DARK: f32 = 150.0;

/// A shadow, where its corner lies from the point its owner stands on, and its
/// size in map units.
pub type Cast = (Arc<RenderImage>, (f32, f32), (f32, f32));

fn shadow(wide: u32, high: u32, blur: f32, dark: impl Fn(f32, f32) -> f32) -> Arc<RenderImage> {
    let image = RgbaImage::from_fn(wide, high, |x, y| {
        let part = dark(x as f32 + 0.5, y as f32 + 0.5);
        Rgba([26, 8, 10, (part * DARK) as u8])
    });
    let image = image::imageops::blur(&image, blur);
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

/// The shadow of a picture of `wide` by `high` map units, with `below` of them
/// under the point where it touches the ground. It has the picture's own shape.
pub fn cast(image: &Arc<RenderImage>, extent: Extent, below: f32) -> Option<Cast> {
    let Extent { wide, high, pad } = extent;
    thread_local! {
        static CAST: RefCell<HashMap<gpui::ImageId, Arc<RenderImage>>> = RefCell::default();
    }
    const EDGE: f32 = 8.0;
    let tall = high - below;
    let corner = (-wide / 2.0 - EDGE, -EDGE);
    let size = (
        (wide + tall * THROWN.0 + EDGE * 2.0).ceil(),
        (tall * THROWN.1 + EDGE * 2.0).ceil(),
    );
    let made = CAST.with_borrow_mut(|cast| {
        if let Some(made) = cast.get(&image.id) {
            return Some(made.clone());
        }
        let pixels = image.as_bytes(0)?;
        let across = image.size(0).width.0 as usize;
        let down = image.size(0).height.0 as usize;
        let fine = across as f32 / (wide + pad * 2.0);
        let made = shadow(size.0 as u32, size.1 as u32, 1.6, |x, y| {
            let up = (y + corner.1) / THROWN.1;
            if up < -4.0 {
                return 0.0;
            }
            let up = up.max(0.0);
            let from = x + corner.0 - up * THROWN.0 + wide / 2.0 + pad;
            let row = tall - up + pad;
            let (px, py) = (from * fine, row * fine);
            if px < 0.0 || py < 0.0 || px as usize >= across || py as usize >= down {
                return 0.0;
            }
            let alpha = pixels[(py as usize * across + px as usize) * 4 + 3];
            // The further from what throws it, the softer.
            f32::from(alpha) / 255.0 * (1.0 - 0.45 * up / tall)
        });
        cast.insert(image.id, made.clone());
        Some(made)
    });
    Some((made?, corner, size))
}

/// Pictures that are made from others, by what they are for.
type Derived = HashMap<(gpui::ImageId, u32), Option<Arc<RenderImage>>>;

/// Make a picture from `image` once. `make` gets its pixels.
fn derive(
    image: &Arc<RenderImage>,
    what: u32,
    make: impl FnOnce(RgbaImage) -> RgbaImage,
) -> Option<Arc<RenderImage>> {
    thread_local! {
        static DERIVED: RefCell<Derived> = RefCell::default();
    }
    DERIVED.with_borrow_mut(|all| {
        all.entry((image.id, what))
            .or_insert_with(|| {
                let size = image.size(0);
                let (wide, high) = (size.width.0 as u32, size.height.0 as u32);
                let pixels = RgbaImage::from_raw(wide, high, image.as_bytes(0)?.to_vec())?;
                let frame = image::Frame::new(make(pixels));
                Some(Arc::new(RenderImage::new(vec![frame])))
            })
            .clone()
    })
}

/// What the water shows of a picture of the size `extent`: upside down,
/// bent by the waves, and fainter with the height. `foot` units of it lie under
/// the point where it touches the ground.
pub fn mirrored(image: &Arc<RenderImage>, extent: Extent, foot: f32) -> Option<Arc<RenderImage>> {
    derive(image, 0, |pixels| {
        let fine = pixels.width() as f32 / extent.whole().0;
        let (across, down) = pixels.dimensions();
        // Rows under the ground have no reflection.
        let ground = down as f32 - (foot + extent.pad) * fine;
        let out = RgbaImage::from_fn(across, down, |x, y| {
            let up = ground - y as f32;
            let far = y as f32 / fine;
            let wave = ((far * 0.55).sin() + (far * 0.23 + 1.0).sin()) * (0.5 + far * 0.02);
            let from = x as f32 + wave * fine;
            if up < 0.0 || from < 0.0 || from as u32 >= across {
                return Rgba([0; 4]);
            }
            let mut p = *pixels.get_pixel(from as u32, up as u32);
            let fade = 1.0 - 0.5 * (y as f32 / ground.max(1.0));
            p.0[3] = (f32::from(p.0[3]) * fade) as u8;
            p
        });
        soften(&out, 0.8 * fine)
    })
}

/// Where a lamp stands from what it lights.
#[derive(Clone, Copy)]
pub struct Lamp {
    /// To the right of it.
    pub right: bool,
    /// Nearer to the viewer, so that it lights the front and not only the rim.
    pub front: bool,
    /// How strong its light is there, up to [`Lamp::MOST`].
    pub power: u32,
}

impl Lamp {
    pub const MOST: u32 = 8;
}

/// The light of a lamp on a picture, as if the picture were round.
pub fn lit(image: &Arc<RenderImage>, lamp: Lamp) -> Option<Arc<RenderImage>> {
    let what = 1 + lamp.power * 4 + u32::from(lamp.right) * 2 + u32::from(lamp.front);
    derive(image, what, |pixels| {
        // Broad and small shapes: a coarse picture of what it covers rises in
        // the middle, and its slope is the side a pixel turns to.
        let (across, down) = pixels.dimensions();
        let small = image::imageops::thumbnail(&pixels, across / 4, down / 4);
        let wide = image::imageops::blur(&small, 3.0);
        let near = image::imageops::blur(&small, 1.2);
        let cover = |of: &RgbaImage, x: i32, y: i32| {
            let x = x.clamp(0, of.width() as i32 - 1) as u32;
            let y = y.clamp(0, of.height() as i32 - 1) as u32;
            f32::from(of.get_pixel(x, y).0[3]) / 255.0
        };
        let side = if lamp.right { 1.0 } else { -1.0 };
        let mut turned = image::GrayImage::from_fn(small.width(), small.height(), |x, y| {
            let (x, y) = (x as i32, y as i32);
            let slope = |of, by| cover(of, x - by, y) - cover(of, x + by, y);
            let to = (slope(&wide, 2) * 1.5 + slope(&near, 1) * 1.1) * side;
            // Lamps stand low, so they reach the upper parts less.
            let low = 0.45 + 0.55 * y as f32 / small.height() as f32;
            let front = if lamp.front { 0.30 } else { -0.05 };
            image::Luma([((to + front).clamp(0.0, 1.0) * low * 255.0) as u8])
        });
        turned =
            image::imageops::resize(&turned, across, down, image::imageops::FilterType::Triangle);
        let power = lamp.power as f32 / Lamp::MOST as f32;
        RgbaImage::from_fn(across, down, |x, y| {
            let p = pixels.get_pixel(x, y).0;
            let light = f32::from(turned.get_pixel(x, y).0[0]) / 255.0;
            let own = (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 765.0;
            // What is dark stays darker, so that its leaves and folds still show.
            let part = light * (0.55 + own * 1.5) * power * f32::from(p[3]) / 255.0;
            // Blue first: a warm light in the colour of what it falls on.
            let warm = |own: u8, light: f32| (f32::from(own) * 0.45 + light * 0.62).min(255.0);
            let color = [warm(p[0], 70.0), warm(p[1], 165.0), warm(p[2], 255.0)];
            let [b, g, r] = color.map(|v| v as u8);
            Rgba([b, g, r, (part.min(0.9) * 255.0) as u8])
        })
    })
}

/// The light of a lamp on a picture whose shape is known. The flame is at `lamp`
/// from the point where the picture touches the ground: to the right, down on the
/// screen, and nearer to the viewer. `foot` is that point in the picture.
pub fn lit_by_shape(
    image: &Arc<RenderImage>,
    turn: &RgbaImage,
    foot: (f32, f32),
    lamp: (f32, f32, f32),
) -> Option<Arc<RenderImage>> {
    // Steps of 4 units are too small to be seen.
    let step = |v: f32| ((v / 4.0).round() as i32 + 128).clamp(0, 255) as u32;
    let what = 1 << 24 | step(lamp.2 / 2.0) << 16 | step(lamp.0) << 8 | step(lamp.1);
    derive(image, what, |pixels| {
        let (across, down) = pixels.dimensions();
        let fine = across as f32 / (turn.width() as f32 / FINE as f32 + PAD as f32 * 2.0);
        RgbaImage::from_fn(across, down, |x, y| {
            let p = pixels.get_pixel(x, y).0;
            let at = |v: u32| (v as f32 + 0.5) / fine - PAD as f32;
            let (u, v) = (at(x), at(y));
            let inside = u >= 0.0 && v >= 0.0;
            let turned = turn.get_pixel_checked((u * FINE as f32) as u32, (v * FINE as f32) as u32);
            let Some(n) = turned.filter(|_| inside && p[3] > 0) else {
                return Rgba([0; 4]);
            };
            // Read blue first: to the viewer, up, to the right.
            let n = [n.0[2], n.0[1], n.0[0]].map(|v| f32::from(v) / 127.0 - 1.0);
            let to = [lamp.0 + foot.0 - u, v - foot.1 - lamp.1, lamp.2];
            let far = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2])
                .sqrt()
                .max(1.0);
            let facing = (n[0] * to[0] + n[1] * to[1] + n[2] * to[2]) / far;
            let near = (1.0 - far / 210.0).max(0.0).powi(2);
            let part = (facing * 0.85 + 0.15).max(0.0) * near * 1.25;
            let own = (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 765.0;
            let part = (part * (0.6 + own)).min(0.8) * f32::from(p[3]);
            let warm =
                |own: u8, light: f32| (f32::from(own) * 0.45 + light * 0.62).min(255.0) as u8;
            Rgba([
                warm(p[0], 70.0),
                warm(p[1], 165.0),
                warm(p[2], 255.0),
                part as u8,
            ])
        })
    })
}

/// A picture right in front of the camera: dark and far out of focus. Leaves
/// `hang` from above or rise from below.
pub fn close(image: &Arc<RenderImage>, hang: bool) -> Option<Arc<RenderImage>> {
    derive(image, 1000 + u32::from(hang), |pixels| {
        // Only the crown, without the trunk and what is empty around it.
        let drawn = || pixels.enumerate_pixels().filter(|(.., p)| p.0[3] > 60);
        let (left, right) = drawn().fold((u32::MAX, 0), |(a, b), (x, ..)| (a.min(x), b.max(x)));
        let (top, foot) = drawn().fold((u32::MAX, 0), |(a, b), (_, y, _)| (a.min(y), b.max(y)));
        if left >= right || top >= foot {
            return pixels;
        }
        let (wide, high) = (right - left, (foot - top) * 7 / 10);
        let crown = image::imageops::crop_imm(&pixels, left, top, wide, high.max(1)).to_image();
        let mut small = image::imageops::thumbnail(&crown, 72, 56);
        if hang {
            small = image::imageops::flip_vertical(&small);
        }
        for p in small.pixels_mut() {
            for c in &mut p.0[..3] {
                *c = (u32::from(*c) * 52 / 100) as u8;
            }
            p.0[3] = (u32::from(p.0[3]) * 90 / 100) as u8;
        }
        // Room for the blur to run into.
        let mut out = RgbaImage::new(small.width() + 24, small.height() + 24);
        image::imageops::replace(&mut out, &small, 12, 12);
        soften(&out, 2.0)
    })
}

/// A cloud of soft wisps. `salt` tells one from another, and `color` has how
/// strong it is in its lowest byte.
pub fn wisps(color: u32, salt: u32) -> Option<Arc<RenderImage>> {
    const WIDE: u32 = 192;
    const HIGH: u32 = 64;
    let name = if salt == 0 { "wisps" } else { "cloud" };
    keep(("", name, color, Finish::default()), || {
        let [r, g, b, most] = color.to_be_bytes();
        let grid = |x: i32, y: i32| noise((x + y * 57) as u32, 40 + salt);
        let soft = |x: f32, y: f32| {
            let ease = |t: f32| t * t * (3.0 - 2.0 * t);
            let (u, v) = (ease(x.fract()), ease(y.fract()));
            let (x, y) = (x as i32, y as i32);
            let row = |y| grid(x, y) * (1.0 - u) + grid(x + 1, y) * u;
            row(y) * (1.0 - v) + row(y + 1) * v
        };
        Some(RgbaImage::from_fn(WIDE, HIGH, |x, y| {
            let (u, v) = (x as f32 / WIDE as f32, y as f32 / HIGH as f32);
            let shape = soft(u * 7.0, v * 3.0) * 0.6 + soft(u * 17.0 + 3.0, v * 7.0) * 0.4;
            let edge = (u * (1.0 - u) * 4.0).min(1.0) * (v * (1.0 - v) * 4.0).min(1.0);
            let part = ((shape - 0.22) * 1.9).clamp(0.0, 1.0) * edge.powf(1.3);
            Rgba([b, g, r, (part * f32::from(most)) as u8])
        }))
    })
}

/// The shadow of a building that covers `cells` and is `high` units tall. The
/// corner is counted from the middle of its first cell.
pub fn cast_block(cells: (i32, i32), high: u32) -> Option<Cast> {
    const EDGE: f32 = 12.0;
    let (across, down) = (cells.0 as f32, cells.1 as f32);
    let far = (high as f32 * THROWN.0, high as f32 * THROWN.1);
    let corner = (-down * 32.0 - EDGE, -16.0 - EDGE);
    let size = (
        ((across + down) * 32.0 + far.0 + EDGE * 2.0).ceil(),
        ((across + down) * 16.0 + far.1 + EDGE * 2.0).ceil(),
    );
    let key = (cells.0 * 1000 + cells.1) as u32 * 1000 + high;
    let made = MADE.with_borrow_mut(|made| {
        let key = ("", "block", key, Finish::default());
        let make = || {
            Some(shadow(size.0 as u32, size.1 as u32, 3.5, |x, y| {
                const STEPS: i32 = 48;
                let (x, y) = (x + corner.0, y + corner.1);
                let under = |i: &i32| {
                    let t = *i as f32 / STEPS as f32;
                    let (x, y) = crate::ground::cell_at(x - far.0 * t, y - far.1 * t);
                    (-0.5..across - 0.5).contains(&x) && (-0.5..down - 0.5).contains(&y)
                };
                (0..=STEPS)
                    .find(under)
                    .map_or(0.0, |i| 1.0 - 0.3 * i as f32 / STEPS as f32)
            }))
        };
        made.entry(key).or_insert_with(make).clone()
    });
    Some((made?, corner, size))
}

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

/// A round mark on the ground, seen from the height of the camera: a ring of a
/// colour and its strength, and less of it inside.
pub fn ring(color: u32) -> Option<Arc<RenderImage>> {
    const WIDE: u32 = 256;
    keep(("", "ring", color, Finish::default()), || {
        let [r, g, b, most] = color.to_be_bytes();
        Some(RgbaImage::from_fn(WIDE, WIDE / 2, |x, y| {
            let at = |v: u32, of: u32| (v as f32 + 0.5) / of as f32 * 2.0 - 1.0;
            let far = at(x, WIDE).hypot(at(y, WIDE / 2));
            let line = (1.0 - ((far - 0.86) / 0.075).powi(2)).max(0.0).sqrt();
            let soft = ((0.99 - far) / 0.13).clamp(0.0, 1.0);
            let inside = 0.10 + 0.30 * (far / 0.86).min(1.0).powi(2);
            let part = line.max(inside * soft);
            Rgba([b, g, r, (part * f32::from(most)) as u8])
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
    // gpui keeps pictures side by side in memory, and one that is drawn larger
    // than it is would show a line of its neighbour. So its rim, which is empty,
    // is left out.
    let texel = wide / image.size(0).width.0 as f32;
    let mask = gpui::ContentMask {
        bounds: bounds.inset(px(texel * 0.75 + 0.5)),
    };
    window.with_content_mask(Some(mask), |window| {
        let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
    });
}

/// The light over a whole scene: a low sun with its rays from the upper left,
/// haze where the land is far, and darkness in the corners.
pub fn atmosphere(region: &'static str, bounds: Bounds<Pixels>, window: &mut Window) {
    const WIDE: u32 = 256;
    const HIGH: u32 = 144;
    let sky = SKY.get().map(|sky| INCIDENTS.iter().position(|i| i == sky));
    let sky = sky.flatten().map_or(0, |number| number as u32 + 1);
    let made = keep((region, "air", sky, Finish::default()), || {
        let mood = air(region);
        let day = !crate::theme::is_dark();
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
            let mut haze = (0.3 - y).max(0.0) / 0.3 * 0.26 * power;
            if sky > 0 {
                haze += 0.13;
            }
            let (cx, cy) = (x - 0.46, y - 0.46);
            let corner = ((cx * cx + cy * cy) * 2.0 - 0.13).clamp(0.0, 1.0);
            let dark = corner * 1.15 * (1.0 - sun);
            let light = (sun + haze).min(0.8);
            let (light, dark) = match day {
                // No dark corners, and a white haze over the far land.
                true => (light * 0.5 + (0.34 - y).max(0.0) * 0.75, 0.0),
                false => (light, dark),
            };
            let alpha = light + dark * (1.0 - light);
            // Dither, or the slow change shows as bands.
            let grain = (noise(px + py * WIDE, 3) - 0.5) / 160.0;
            let part = (light / alpha.max(0.001) * 100.0) as u32;
            let sun = if day {
                mix(mood.sun, 0xffffff, 60)
            } else {
                mood.sun
            };
            let [_, r, g, b] = mix(mood.shade, sun, part.min(100)).to_be_bytes();
            Rgba([b, g, r, ((alpha + grain).clamp(0.0, 0.86) * 255.0) as u8])
        }))
    });
    if let Some(image) = made {
        let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
    }
}

/// What floats in the air. Some of it is so near that it is only a soft disc.
pub fn motes(region: &str, bounds: Bounds<Pixels>, window: &mut Window) {
    const COUNT: u32 = 46;
    if is_still() {
        return;
    }
    let t = clock();
    let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (wide, high) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let unit = high / 720.0;
    let mote = air(region).mote;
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
    fn a_blurred_picture_fits_in_its_margin() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4" fill="#40a040"/></svg>"##;
        let of = |blur| {
            let finish = Finish {
                blur,
                ..Finish::default()
            };
            sprite("misty_lake", "test", 0, 10, finish, || svg.into()).expect("drawn")
        };
        let side = |image: &RenderImage| image.size(0).width.0 as u32;
        assert_eq!(side(&of(0)), (10 + PAD * 2) * FINE);
        assert_eq!(side(&of(2)), 10 + PAD * 2);
        assert_eq!(of(2).as_bytes(0).expect("one frame")[3], 0);
    }
}
