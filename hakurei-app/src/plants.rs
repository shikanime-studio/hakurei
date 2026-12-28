//! Plants, rocks and the ground as pixels of a material and a tone. A region
//! gives them its colours and its light, so one drawing serves all of them.
//!
//! The drawings are made by a script. See docs/design/asset-sources.md.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Rgba, RgbaImage, imageops};

use crate::diorama::{self, FINE, Finish, MARGIN, Mood};
use crate::people;
use crate::scenery::{Tint, mix};

/// One picture of a sheet, in map units. A plant stands at the middle of it,
/// `BELOW` units above its lower edge.
pub const WIDE: u32 = 96;
pub const HIGH: u32 = 136;
pub const BELOW: u32 = 26;
/// The same for trees, which stand high over a person.
pub const TREE: (u32, u32, u32) = (152, 190, 32);
/// The same for the old cherry tree.
pub const GREAT: (u32, u32, u32) = (272, 282, 38);

/// Width and height of one picture of a sheet, and how much of it lies below the
/// point where the plant stands.
pub fn size(sheet: &str) -> (u32, u32, u32) {
    match sheet {
        "great" => GREAT,
        "broad" | "pine" | "bare" | "bamboo" => TREE,
        _ => (WIDE, HIGH, BELOW),
    }
}

const SHEETS: &[(&str, &[u8])] = &[
    ("broad", include_bytes!("../assets/plants/broad.png")),
    ("pine", include_bytes!("../assets/plants/pine.png")),
    ("bare", include_bytes!("../assets/plants/bare.png")),
    ("bamboo", include_bytes!("../assets/plants/bamboo.png")),
    ("rock", include_bytes!("../assets/plants/rock.png")),
    ("bush", include_bytes!("../assets/plants/bush.png")),
    ("tuft", include_bytes!("../assets/plants/tuft.png")),
    ("flowers", include_bytes!("../assets/plants/flowers.png")),
    ("great", include_bytes!("../assets/plants/great.png")),
];

/// The colours of a material from its shade to its light.
type Ramp = [u32; 4];

struct Ramps([Ramp; 5]);

impl Ramps {
    /// In the order of the materials: leaves, wood, rock, flowers and grass.
    fn new(tint: Tint, mood: Mood) -> Self {
        let ramp = |dark: u32, light: u32, glow: u32| {
            [
                mix(mix(dark, 0x101020, 45), mood.shade, 40),
                mix(dark, mood.shade, 12),
                light,
                mix(light, mood.sun, glow * mood.strength / 100),
            ]
        };
        let [dark, light] = tint.leaves;
        let [_, side, top] = tint.rock;
        Self([
            ramp(dark, light, 75),
            ramp(
                mix(tint.trunk, 0x201828, 30),
                mix(tint.trunk, 0xb0a090, 32),
                70,
            ),
            ramp(side, mix(top, 0xb0aca8, 15), 70),
            [
                mix(tint.flowers, mood.shade, 45),
                mix(tint.flowers, mood.shade, 12),
                tint.flowers,
                mix(tint.flowers, 0xffffff, 35),
            ],
            ramp(
                mix(tint.grass, 0x182020, 35),
                mix(tint.grass, 0xc8c080, 16),
                60,
            ),
        ])
    }

    fn color(&self, material: u8, tone: u8) -> u32 {
        let ramp = self.0[(material as usize / 50).min(4)];
        let at = u32::from(tone) * 300 / 255;
        let step = (at / 100).min(2);
        mix(
            ramp[step as usize],
            ramp[step as usize + 1],
            at - step * 100,
        )
    }
}

/// How many drawings a sheet has.
pub fn variants(sheet: &str) -> u32 {
    match sheet {
        "broad" => 5,
        "bare" | "bush" => 3,
        "great" => 1,
        _ => 4,
    }
}

/// A plant or a rock in the colours of `region`, with [`MARGIN`] empty pixels
/// on every side.
pub fn picture(
    region: &'static str,
    sheet: &'static str,
    variant: u32,
    tint: Tint,
    faint: bool,
    blur: u8,
) -> Option<Arc<RenderImage>> {
    thread_local! {
        static OPEN: RefCell<HashMap<&'static str, Option<RgbaImage>>> = RefCell::default();
    }
    let finish = Finish {
        faint,
        blur,
        ..Finish::default()
    };
    diorama::made(region, sheet, variant, finish, || {
        let (wide, high, _) = size(sheet);
        let ramps = Ramps::new(tint, diorama::mood(region));
        OPEN.with_borrow_mut(|open| {
            let (_, png) = SHEETS.iter().find(|(name, _)| *name == sheet)?;
            let all = open.entry(sheet).or_insert_with(|| people::pixels(png));
            let (wide, high) = (wide * FINE, high * FINE);
            let drawing = imageops::crop_imm(all.as_ref()?, variant * wide, 0, wide, high);
            let mut out = RgbaImage::new(wide + MARGIN * 2, high + MARGIN * 2);
            for (x, y, p) in drawing.to_image().enumerate_pixels() {
                // Read blue first, so the material is last.
                let [_, tone, material, a] = p.0;
                if a > 0 {
                    let [_, r, g, b] = ramps.color(material, tone).to_be_bytes();
                    let a = if faint { a / 3 } else { a };
                    out.put_pixel(x + MARGIN, y + MARGIN, Rgba([b, g, r, a]));
                }
            }
            Some(out)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sheet_holds_its_drawings() {
        for (name, png) in SHEETS {
            let (wide, high, _) = size(name);
            let drawn = people::pixels(png).expect(name).dimensions();
            let wanted = (wide * variants(name) * FINE, high * FINE);
            assert_eq!(drawn, wanted, "{name}");
        }
    }

    #[test]
    fn a_tone_runs_from_shade_to_light() {
        let tint = Tint {
            leaves: [0x204020, 0x408040],
            trunk: 0x604030,
            rock: [0x808080, 0x606060, 0xa0a0a0],
            flowers: 0xffc0d0,
            grass: 0x507040,
        };
        let ramps = Ramps::new(tint, diorama::mood("hakurei_shrine"));
        let sum = |color: u32| color.to_be_bytes().map(u32::from).iter().sum::<u32>();
        for material in [0, 50, 100, 150, 200] {
            let tones: Vec<_> = (0..=17)
                .map(|i| sum(ramps.color(material, i * 15)))
                .collect();
            assert!(tones.is_sorted(), "{material}: {tones:?}");
        }
    }
}
