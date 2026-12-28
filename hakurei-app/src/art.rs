//! Artwork compiled into the binary, so an installed client needs no asset
//! directory next to it. Sources and licenses: docs/design/asset-sources.md.
//!
//! The pictures of people are in `people` and those of plants in `plants`. SVGs
//! are drawn here instead of through gpui's `img`: gpui 0.2 swaps red and blue in
//! an embedded SVG, and always draws it at its natural size.

use std::cell::Cell;
use std::sync::Arc;

use gpui::{IntoElement, RenderImage};
use hakurei_content::{
    EIRIN, KAGUYA, KOMACHI, MEILING, MOKOU, MOMIJI, NITORI, PARSEE, REISEN, TEWI, YOUMU, YUUGI,
    YUYUKO,
};
use hakurei_core::world::character::{CIRNO, ClassId, MARISA, REIMU, REMILIA};
use resvg::{tiny_skia, usvg};

use crate::people;

/// Pixel heights a figure is drawn at. A window can be resized to any size and
/// gpui keeps every image it has shown, so sizes are limited to a few, close
/// enough together that shrinking one to fit does not break its outlines.
const FIGURE_HEIGHTS: [u32; 11] = [40, 56, 72, 96, 128, 160, 208, 272, 360, 480, 640];

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
}

/// Tell the art how many pixels the window has per logical pixel.
pub fn set_scale(scale: f32) {
    SCALE.set(scale);
}

/// Draw an SVG `height` pixels tall.
pub fn draw(svg: &str, height: u32) -> Option<RenderImage> {
    let image = raster(svg, height)?;
    Some(RenderImage::new(vec![image::Frame::new(image)]))
}

/// The pixels of an SVG drawn `height` pixels tall, blue first as gpui wants.
pub fn raster(svg: &str, height: u32) -> Option<image::RgbaImage> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let scale = height as f32 / tree.size().height();
    let width = (tree.size().width() * scale).round() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // gpui wants BGRA with straight alpha.
    let bgra = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.blue(), c.green(), c.red(), c.alpha()]
        })
        .collect();
    image::RgbaImage::from_raw(width, height, bgra)
}

/// A standing character by lower-case given name (3:4, feet at the bottom
/// centre), to be shown `height` logical pixels tall.
pub fn figure(name: &str, height: f32) -> Option<Arc<RenderImage>> {
    people::portrait(name, pixels(height))
}

/// How many pixels tall to draw what is shown `height` logical pixels tall.
pub fn pixels(height: f32) -> u32 {
    let wanted = (height * SCALE.get()).ceil() as u32;
    FIGURE_HEIGHTS
        .into_iter()
        .find(|h| *h >= wanted)
        .unwrap_or(640)
}

/// The name of a playable or enemy class's figure, if it has one.
pub fn class_name(class: ClassId) -> Option<&'static str> {
    match class {
        REIMU => Some("reimu"),
        MARISA => Some("marisa"),
        CIRNO => Some("cirno"),
        REMILIA => Some("remilia"),
        MEILING => Some("meiling"),
        YOUMU => Some("youmu"),
        YUYUKO => Some("yuyuko"),
        MOKOU => Some("mokou"),
        REISEN => Some("reisen"),
        TEWI => Some("tewi"),
        KAGUYA => Some("kaguya"),
        EIRIN => Some("eirin"),
        MOMIJI => Some("momiji"),
        NITORI => Some("nitori"),
        YUUGI => Some("yuugi"),
        PARSEE => Some("parsee"),
        KOMACHI => Some("komachi"),
        _ => None,
    }
}

/// The figure of a playable or enemy class, if it has one.
pub fn class_figure(class: ClassId, height: f32) -> Option<Arc<RenderImage>> {
    figure(class_name(class)?, height)
}

/// The land of a zone filling the parent, which must be `relative`. It moves, so
/// it belongs at the bottom of a whole screen.
pub fn backdrop_layer(zone: &str) -> Option<impl IntoElement + use<>> {
    Some(crate::zone_art::vista(zone))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_in_a_battle_has_a_figure() {
        for scenario in hakurei_content::all_scenarios() {
            for unit in &scenario.spawns {
                assert!(
                    class_name(unit.class).is_some_and(people::known),
                    "{}",
                    unit.class
                );
            }
        }
    }

    #[test]
    fn colours_reach_gpui_as_bgra() {
        let red = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><rect width="1" height="1" fill="#ff0000"/></svg>"##;
        let image = raster(red, 1).expect("drawn");
        assert_eq!(image.as_raw()[..], [0, 0, 255, 255]);
    }
}
