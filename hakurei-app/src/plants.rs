//! Plants, rocks and the ground as pixels of a material and a tone. A region
//! gives them its colours and its light, so one drawing serves all of them.
//!
//! The drawings are made by a script. See docs/design/asset-sources.md.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Rgba, RgbaImage, imageops};

use crate::danmaku::noise;
use crate::diorama::{self, Finish, Mood, PAD};
use crate::people;
use crate::scenery::{Tint, mix};

/// One picture of a sheet, in map units. A plant stands at the middle of it,
/// `BELOW` units above its lower edge.
pub const WIDE: u32 = 96;
pub const HIGH: u32 = 136;
pub const BELOW: u32 = 26;
/// The same for the old cherry tree.
pub const GREAT: (u32, u32, u32) = (208, 216, 30);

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

/// A plant or a rock in the colours of `region`, with [`PAD`] empty pixels on
/// every side.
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
        let (wide, high) = match sheet {
            "great" => (GREAT.0, GREAT.1),
            _ => (WIDE, HIGH),
        };
        let ramps = Ramps::new(tint, diorama::mood(region));
        OPEN.with_borrow_mut(|open| {
            let (_, png) = SHEETS.iter().find(|(name, _)| *name == sheet)?;
            let all = open.entry(sheet).or_insert_with(|| people::pixels(png));
            let drawing = imageops::crop_imm(all.as_ref()?, variant * wide, 0, wide, high);
            let mut out = RgbaImage::new(wide + PAD * 2, high + PAD * 2);
            for (x, y, p) in drawing.to_image().enumerate_pixels() {
                // Read blue first, so the material is last.
                let [_, tone, material, a] = p.0;
                if a > 0 {
                    let [_, r, g, b] = ramps.color(material, tone).to_be_bytes();
                    let a = if faint { 80 } else { 255 };
                    out.put_pixel(x + PAD, y + PAD, Rgba([b, g, r, a]));
                }
            }
            Some(out)
        })
    })
}

/// The ragged end of the grass over one side of the cell beside it: a path, or
/// water with its wet bank. Sides count from the north-east, clockwise. The
/// picture covers the 64 by 32 units of that cell.
pub fn edge(
    side: u32,
    variant: u32,
    grass: u32,
    water: bool,
    blur: u8,
) -> Option<Arc<RenderImage>> {
    // Few enough colours to keep a picture of each.
    let grass = grass & 0xf8f8f8;
    let finish = Finish {
        flat: true,
        faint: water,
        blur,
        ..Finish::default()
    };
    let name = ["edge0", "edge1", "edge2", "edge3"][side as usize % 4];
    diorama::made("", name, grass << 3 | variant, finish, || {
        let mut out = RgbaImage::new(64 + PAD * 2, 32 + PAD * 2);
        let seed = side * 1000 + variant * 100;
        // How far the grass reaches in at `t` along the side.
        let reach = |t: f32| {
            let at = |t: f32| {
                let k = t.max(0.0);
                let (i, f) = (k as u32, k.fract());
                noise(seed + i, 21) * (1.0 - f) + noise(seed + i + 1, 21) * f
            };
            // The ends are the same everywhere, so that cells join.
            let ends = (t * (1.0 - t) * 5.0).min(1.0);
            0.11 + ends * (at(t * 5.0) * 0.17 + at(t * 17.0 + 30.0) * 0.07 - 0.10)
        };
        for (x, y) in (0..32u32).flat_map(|y| (0..64u32).map(move |x| (x, y))) {
            // Along the cell's axes, from 0 to 1.
            let across = (x as f32 + 0.5 - 32.0) / 64.0;
            let down = (y as f32 + 0.5) / 32.0;
            let (u, v) = (down + across, down - across);
            if !(-0.02..=1.02).contains(&u) || !(-0.02..=1.02).contains(&v) {
                continue;
            }
            let (t, inward) = match side % 4 {
                0 => (u, v),
                1 => (v, 1.0 - u),
                2 => (u, 1.0 - v),
                _ => (v, u),
            };
            let over = reach(t) - inward;
            let grain = noise(seed + x + y * 71, 22);
            let (color, alpha) = if over > 0.0 {
                // Blades at the end of it, lighter and darker.
                let light = (grain * 26.0) as u32;
                let color = match grain > 0.55 {
                    true => mix(grass, 0xd8d090, light - 13),
                    false => mix(grass, 0x101828, 18 - light),
                };
                (color, 255)
            } else if over > -0.07 {
                (0x0a_0a1c, if water { 150 } else { 84 })
            } else if water && over > -0.13 + grain * 0.03 {
                (0xe4_eef4, 96)
            } else {
                continue;
            };
            let [_, r, g, b] = color.to_be_bytes();
            out.put_pixel(x + PAD, y + PAD, Rgba([b, g, r, alpha]));
        }
        Some(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sheet_holds_its_drawings() {
        for (name, png) in SHEETS {
            let (wide, high) = match *name {
                "great" => (GREAT.0, GREAT.1),
                _ => (WIDE, HIGH),
            };
            let size = people::pixels(png).expect(name).dimensions();
            assert_eq!(size, (wide * variants(name), high), "{name}");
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
