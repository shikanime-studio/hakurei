//! Buildings and landmarks: renders of 3D models as pixels of a material and a
//! tone, and how each pixel turns. A region gives them its colours and its light,
//! and lanterns light them by their shape.
//!
//! The pictures are made by `art/buildings.py`. See docs/design/asset-sources.md.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Rgba, RgbaImage, imageops};

use crate::diorama::{self, FINE, Finish, MARGIN, Mood};
use crate::people;
use crate::scenery::mix;

macro_rules! models {
    ($($name:literal),* $(,)?) => {
        &[$((
            $name,
            include_bytes!(concat!("../assets/buildings/", $name, ".png")),
            include_bytes!(concat!("../assets/buildings/", $name, "_turn.png")),
        )),*]
    };
}

type Models = &'static [(&'static str, &'static [u8], &'static [u8])];

const MODELS: Models = models!(
    "hall22", "hall31", "hall32", "hall41", "shrine", "wings", "torii", "box", "lantern", "stone",
    "sign",
);

/// Width and height of a landmark's picture in map units, and how much of it lies
/// below the middle of its foot.
pub type Size = ((f32, f32), f32);

pub const TORII: Size = ((180.0, 158.0), 32.0);
pub const BOX: Size = ((48.0, 44.0), 13.0);
pub const LANTERN: Size = ((56.0, 84.0), 16.0);
pub const STONE: Size = ((52.0, 64.0), 14.0);
pub const SIGN: Size = ((56.0, 60.0), 12.0);

/// One cell of a building with wings, which no single roof can cover. The middle
/// of the cell lies 16 units above the lower edge.
pub const WING: (f32, f32) = (64.0, 118.0);
/// The shapes of such a cell, in the order of the picture. `near` tells which
/// cells around it belong to the building as well: bit `(y + 1) * 3 + x + 1` for
/// the one at `x`, `y` from here.
const WINGS: [u16; 39] = [
    27, 31, 54, 55, 56, 59, 61, 62, 63, 88, 91, 120, 146, 147, 150, 155, 176, 210, 216, 217, 218,
    248, 255, 304, 311, 312, 402, 432, 434, 436, 438, 440, 472, 496, 504, 505, 507, 508, 510,
];

/// How far the eaves of a hall reach over the sides of its cells.
pub const EAVES: f32 = 32.0;

/// Size of the picture of a hall of `x` by `y` cells: its width, its height and
/// how far the middle of its first cell lies under its upper edge. The roof of a
/// `shrine` is steeper and has crossed boards on its ridge.
pub fn hall_size((x, y): (i32, i32), shrine: bool) -> (f32, f32, f32) {
    let (x, y) = (x as f32, y as f32);
    let (steep, over) = if shrine { (26.0, 28.0) } else { (19.0, 8.0) };
    let rise = 66.0 + x.min(y) * steep + over;
    let wide = (x + y) * 32.0 + EAVES * 2.0;
    (wide, (x + y) * 16.0 + rise + 4.0, rise + 16.0)
}

/// The colours of the walls and the roof.
#[derive(Clone, Copy)]
pub struct Paint {
    pub walls: u32,
    pub roof: u32,
}

/// From dark to light, for each material that `art/buildings.py` lists.
fn ramps(paint: Paint, mood: Mood) -> [[u32; 4]; 11] {
    let ramp = |color: u32| {
        [
            mix(mix(color, 0x0c0c20, 68), mood.shade, 35),
            mix(mix(color, 0x101020, 22), mood.shade, 14),
            mix(color, mood.sun, mood.strength / 8),
            mix(mix(color, 0xffffff, 12), mood.sun, mood.strength * 7 / 10),
        ]
    };
    let mut all = [
        paint.walls,
        0x5a342a,
        0x8d8894,
        0,
        paint.roof,
        mix(paint.roof, 0x1a1624, 24),
        0xd23c31,
        0x342b3c,
        0xf2eadb,
        0xb07844,
        0xe2b95c,
    ]
    .map(ramp);
    // Paper and glass with a lamp behind them have no shade.
    all[3] = [0xb05a28, 0xe8973f, 0xffc566, 0xffeab0];
    all
}

fn color(ramps: &[[u32; 4]; 11], material: u8, tone: u8) -> u32 {
    let ramp = ramps[(material as usize / 20).min(10)];
    let at = u32::from(tone) * 300 / 255;
    let step = (at / 100).min(2);
    let part = at - step * 100;
    mix(ramp[step as usize], ramp[step as usize + 1], part)
}

/// Which way each pixel of a picture turns, without its margin.
pub type Turn = Rc<RgbaImage>;

type Opened = Option<(RgbaImage, RgbaImage)>;

thread_local! {
    static TURNS: RefCell<HashMap<gpui::ImageId, Turn>> = RefCell::default();
    static OPEN: RefCell<HashMap<&'static str, Opened>> = RefCell::default();
}

/// How a picture that was made here turns.
pub fn turn(image: &RenderImage) -> Option<Turn> {
    TURNS.with_borrow(|turns| turns.get(&image.id).cloned())
}

/// The part at `x`, `y` of a model's pictures, `wide` by `high` pixels large.
/// `None` is all of it.
fn draw(
    region: &'static str,
    name: &'static str,
    variant: u32,
    part: Option<(u32, u32, u32, u32)>,
    paint: Paint,
    finish: Finish,
) -> Option<Arc<RenderImage>> {
    let mut turned = None;
    let image = diorama::made(region, name, variant, finish, || {
        OPEN.with_borrow_mut(|open| {
            let opened = open.entry(name).or_insert_with(|| {
                let (_, drawn, turn) = MODELS.iter().find(|(n, ..)| *n == name)?;
                Some((people::pixels(drawn)?, people::pixels(turn)?))
            });
            let (drawn, turn) = opened.as_ref()?;
            let (x, y, wide, high) = part.unwrap_or((0, 0, drawn.width(), drawn.height()));
            let ramps = ramps(paint, diorama::mood(region));
            let mut out = RgbaImage::new(wide + MARGIN * 2, high + MARGIN * 2);
            let part = imageops::crop_imm(drawn, x, y, wide, high).to_image();
            for (x, y, p) in part.enumerate_pixels().filter(|(.., p)| p.0[3] > 0) {
                // Read blue first, so the material is third.
                let [_, tone, material, a] = p.0;
                let [_, r, g, b] = color(&ramps, material, tone).to_be_bytes();
                let a = if finish.faint { a / 3 } else { a };
                out.put_pixel(x + MARGIN, y + MARGIN, Rgba([b, g, r, a]));
            }
            turned = Some(imageops::crop_imm(turn, x, y, wide, high).to_image());
            Some(out)
        })
    })?;
    if let Some(turn) = turned {
        TURNS.with_borrow_mut(|turns| turns.insert(image.id, Rc::new(turn)));
    }
    Some(image)
}

/// Whether a hall of `size` cells in `region` is the shrine.
pub fn is_shrine(region: &str, size: (i32, i32)) -> bool {
    region == "hakurei_shrine" && size == (3, 2)
}

/// A hall with a tiled roof over `size` cells.
pub fn hall(
    region: &'static str,
    size: (i32, i32),
    shrine: bool,
    paint: Paint,
    finish: Finish,
) -> Option<Arc<RenderImage>> {
    let name = match size {
        _ if shrine => "shrine",
        (2, 2) => "hall22",
        (3, 1) => "hall31",
        (3, 2) => "hall32",
        (4, 1) => "hall41",
        _ => return None,
    };
    draw(region, name, 0, None, paint, finish)
}

/// One cell of a building with wings.
pub fn wing(
    region: &'static str,
    near: u16,
    window: bool,
    paint: Paint,
    finish: Finish,
) -> Option<Arc<RenderImage>> {
    let column = WINGS.iter().position(|n| *n == near)? as u32;
    let (wide, high) = (WING.0 as u32 * FINE, WING.1 as u32 * FINE);
    let row = u32::from(window);
    // Colours blend near a border, and each blend has its own picture.
    let [_, r, g, b] = paint.walls.to_be_bytes().map(|v| u32::from(v) >> 3);
    let variant = (r << 10 | g << 5 | b) << 8 | column << 1 | row;
    let part = (column * wide, row * high, wide, high);
    draw(region, "wings", variant, Some(part), paint, finish)
}

/// A landmark in its own colours.
pub fn landmark(
    region: &'static str,
    name: &'static str,
    finish: Finish,
) -> Option<Arc<RenderImage>> {
    let paint = Paint {
        walls: 0xffffff,
        roof: 0x404048,
    };
    draw(region, name, 0, None, paint, finish)
}

#[cfg(test)]
mod tests {
    use hakurei_content::{Terrain, land};
    use hakurei_core::world::grid::Coord;

    use super::*;

    const PLAIN: Paint = Paint {
        walls: 0xc0b0a0,
        roof: 0x405060,
    };

    #[test]
    fn every_model_opens_in_its_size() {
        let size = |name: &str| {
            let (_, drawn, turn) = MODELS.iter().find(|(n, ..)| *n == name).expect("listed");
            let drawn = people::pixels(drawn).expect("a picture").dimensions();
            assert_eq!(drawn, people::pixels(turn).expect("a picture").dimensions());
            ((drawn.0 / FINE) as f32, (drawn.1 / FINE) as f32)
        };
        for (name, (wanted, _)) in [
            ("torii", TORII),
            ("box", BOX),
            ("lantern", LANTERN),
            ("stone", STONE),
            ("sign", SIGN),
        ] {
            assert_eq!(size(name), wanted, "{name}");
        }
        for (x, y) in [(2, 2), (3, 1), (3, 2), (4, 1)] {
            let (wide, high, _) = hall_size((x, y), false);
            assert_eq!(size(&format!("hall{x}{y}")), (wide, high));
        }
        let (wide, high, _) = hall_size((3, 2), true);
        assert_eq!(size("shrine"), (wide, high));
        assert_eq!(size("wings"), (WING.0 * WINGS.len() as f32, WING.1 * 2.0));
    }

    #[test]
    fn every_wall_of_the_land_has_a_model() {
        let (wide, high) = land().size();
        let wall = |x, y| land().terrain(Coord::new(x, y)) == Terrain::Wall;
        for (x, y) in (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))) {
            if !wall(x, y) {
                continue;
            }
            let found = match crate::zone_art::hall(Coord::new(x, y)) {
                Some((a, b)) => {
                    let size = (b.x - a.x + 1, b.y - a.y + 1);
                    hall("misty_lake", size, false, PLAIN, Finish::default())
                }
                None => {
                    let near = (0..9)
                        .filter(|i| wall(x + i % 3 - 1, y + i / 3 - 1))
                        .fold(0, |all, i| all | 1 << i);
                    wing("misty_lake", near, false, PLAIN, Finish::default())
                }
            };
            let image = found.unwrap_or_else(|| panic!("add the wall at {x} {y} to buildings.py"));
            assert!(turn(&image).is_some());
        }
    }
}
