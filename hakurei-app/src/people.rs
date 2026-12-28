//! Everybody in Gensokyo: small pictures from eight sides with a
//! walk for the land and the battles, and a larger one for the screens.
//!
//! The pictures are renders of small models made for this game. See
//! docs/design/asset-sources.md.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;
use image::RgbaImage;
use image::imageops;

use crate::diorama::{self, FINE};

macro_rules! pngs {
    ($dir:literal: $($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../assets/", $dir, "/", $name, ".png")))),*]
    };
}

type Pictures = &'static [(&'static str, &'static [u8])];

const SHEETS: Pictures = pngs!("people":
    "akyuu", "alice", "aya", "cirno", "eirin", "fairy", "kaguya", "keine",
    "komachi", "marisa", "meiling", "mokou", "momiji", "nitori", "parsee", "patchouli", "reimu",
    "reisen", "remilia", "sakuya", "sanae", "satori", "tane", "tewi",
    "traveller0", "traveller1", "traveller2", "traveller3", "traveller4",
    "traveller5", "youmu", "yuugi", "yuyuko",
);

const PORTRAITS: Pictures = pngs!("portraits":
    "akyuu", "alice", "aya", "cirno", "eirin", "fairy", "kaguya", "keine",
    "komachi", "marisa", "meiling", "mokou", "momiji", "nitori", "parsee", "patchouli", "reimu",
    "reisen", "remilia", "sakuya", "sanae", "satori", "tane", "tewi", "youmu",
    "yuugi", "yuyuko",
);

/// Other players, each in a robe of another colour.
pub const TRAVELLERS: [&str; 6] = [
    "traveller0",
    "traveller1",
    "traveller2",
    "traveller3",
    "traveller4",
    "traveller5",
];

/// One picture of a sheet, in map units. They stand at the middle of it, with
/// their feet `BELOW` units above its lower edge.
pub const WIDE: u32 = 64;
pub const HIGH: u32 = 96;
pub const BELOW: u32 = 8;
/// How tall a grown person stands.
pub const TALL: u32 = 64;
/// How large somebody is in the land, for the size of their picture. Everything
/// else has its size beside them: see "One scale" in docs/design/art-direction.md.
pub const SCALE: f32 = 0.8;

/// The side somebody turns to, as seen on the screen. The order is that of the
/// rows of a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Facing {
    Down,
    DownRight,
    Right,
    UpRight,
    Up,
    UpLeft,
    Left,
    DownLeft,
}

impl Facing {
    /// Along a way in the land, where x leads to the lower right of the screen
    /// and y to the lower left. `None` for no way at all.
    pub fn along((x, y): (f32, f32)) -> Option<Self> {
        const ROUND: [Facing; 8] = [
            Facing::Down,
            Facing::DownRight,
            Facing::Right,
            Facing::UpRight,
            Facing::Up,
            Facing::UpLeft,
            Facing::Left,
            Facing::DownLeft,
        ];
        if x == 0.0 && y == 0.0 {
            return None;
        }
        let turn = (x - y).atan2(x + y) / std::f32::consts::FRAC_PI_4;
        Some(ROUND[(turn.round() as i32).rem_euclid(8) as usize])
    }

    /// From one cell towards another.
    pub fn towards(from: (i32, i32), to: (i32, i32)) -> Option<Self> {
        Self::along(((to.0 - from.0) as f32, (to.1 - from.1) as f32))
    }
}

/// How somebody stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pose {
    pub facing: Facing,
    /// Standing, or the left or the right foot in front.
    pub stride: u8,
}

impl Pose {
    pub fn standing(facing: Facing) -> Self {
        Self { facing, stride: 0 }
    }

    /// On the way, after `steps` steps.
    pub fn walking(facing: Facing, steps: f32) -> Self {
        // Over one cell a foot goes forward and the other one follows.
        let stride = match steps.fract() {
            t if !(0.2..0.8).contains(&t) => 0,
            _ => 1 + (steps as u32 % 2) as u8,
        };
        Self { facing, stride }
    }
}

fn find(all: Pictures, name: &str) -> Option<(&'static str, &'static [u8])> {
    all.iter().find(|(n, _)| *n == name).copied()
}

/// The pixels of a picture, blue first as gpui wants.
pub fn pixels(png: &[u8]) -> Option<RgbaImage> {
    let mut image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    image.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Some(image)
}

/// Somebody in the light of `region`. The picture is [`WIDE`] by [`HIGH`] and
/// has [`diorama::PAD`] more on every side, in map units.
pub fn sprite(region: &'static str, name: &str, pose: Pose, blur: u8) -> Option<Arc<RenderImage>> {
    thread_local! {
        static OPEN: RefCell<HashMap<&'static str, Option<RgbaImage>>> = RefCell::default();
    }
    let (name, png) = find(SHEETS, name)?;
    let (column, row) = (u32::from(pose.stride), pose.facing as u32);
    diorama::person(region, name, column + row * 3, blur, || {
        OPEN.with_borrow_mut(|open| {
            let sheet = open.entry(name).or_insert_with(|| pixels(png)).as_ref()?;
            let (wide, high) = (WIDE * FINE, HIGH * FINE);
            let view = imageops::crop_imm(sheet, column * wide, row * high, wide, high);
            Some(view.to_image())
        })
    })
}

/// How tall somebody is with all they wear on their head, in pixels.
pub fn tall(name: &str) -> u32 {
    thread_local! {
        static KNOWN: RefCell<HashMap<&'static str, u32>> = RefCell::default();
    }
    let Some((name, png)) = find(SHEETS, name) else {
        return TALL;
    };
    KNOWN.with_borrow_mut(|known| {
        *known.entry(name).or_insert_with(|| {
            let top = pixels(png).and_then(|sheet| {
                let solid = |y: u32| (0..WIDE * FINE).any(|x| sheet.get_pixel(x, y).0[3] > 99);
                (0..HIGH).find(|y| solid(*y * FINE))
            });
            top.map_or(TALL, |top| HIGH - BELOW - top)
        })
    })
}

/// Somebody seen from nearer (3:4), `height` pixels tall.
pub fn portrait(name: &str, height: u32) -> Option<Arc<RenderImage>> {
    thread_local! {
        static DRAWN: RefCell<HashMap<(&'static str, u32), Arc<RenderImage>>> =
            RefCell::default();
    }
    let (name, png) = find(PORTRAITS, name)?;
    DRAWN.with_borrow_mut(|drawn| {
        if let Some(image) = drawn.get(&(name, height)) {
            return Some(image.clone());
        }
        let mut image = pixels(png)?;
        if height < image.height() {
            // gpui skips pixels when it shrinks a picture by much.
            image = imageops::thumbnail(&image, height * 3 / 4, height);
        }
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(image)]));
        drawn.insert((name, height), image.clone());
        Some(image)
    })
}

/// Whether there are pictures of somebody.
#[cfg(test)]
pub fn known(name: &str) -> bool {
    find(SHEETS, name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_opens_in_its_size() {
        for (name, png) in SHEETS {
            let size = pixels(png).expect(name).dimensions();
            assert_eq!(size, (WIDE * 3 * FINE, HIGH * 8 * FINE), "{name}");
        }
        for (name, png) in PORTRAITS {
            assert_eq!(pixels(png).expect(name).dimensions(), (396, 528), "{name}");
            assert!(known(name), "{name}");
        }
    }

    #[test]
    fn the_land_turns_people_as_the_screen_shows_it() {
        let to = |x, y| Facing::towards((5, 5), (5 + x, 5 + y));
        assert_eq!(to(1, 0), Some(Facing::DownRight));
        assert_eq!(to(0, 1), Some(Facing::DownLeft));
        assert_eq!(to(-1, 0), Some(Facing::UpLeft));
        assert_eq!(to(0, -1), Some(Facing::UpRight));
        assert_eq!(to(3, 3), Some(Facing::Down));
        assert_eq!(to(2, -2), Some(Facing::Right));
        assert_eq!(to(-2, 2), Some(Facing::Left));
        assert_eq!(to(-1, -1), Some(Facing::Up));
        assert_eq!(to(0, 0), None);
    }

    #[test]
    fn colours_reach_gpui_as_bgra() {
        // Reimu wears red.
        let (_, png) = find(PORTRAITS, "reimu").expect("drawn");
        let image = pixels(png).expect("opens");
        let sum = |i: usize| image.pixels().map(|p| u64::from(p.0[i])).sum::<u64>();
        assert!(sum(2) > sum(0));
    }

    #[test]
    fn the_feet_take_turns() {
        let stride = |steps| Pose::walking(Facing::Down, steps).stride;
        assert_eq!([0.0, 0.5, 1.0, 1.5, 2.0].map(stride), [0, 1, 0, 2, 0]);
    }
}
