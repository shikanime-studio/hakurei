//! Artwork compiled into the binary, so an installed client needs no asset
//! directory next to it. Sources and licenses: docs/design/asset-sources.md.

use std::sync::{Arc, LazyLock};

use gpui::{Image, ImageFormat};
use hakurei_core::world::character::{CIRNO, ClassId, MARISA, REIMU, REMILIA};

macro_rules! png {
    ($path:literal) => {
        LazyLock::new(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!(concat!("../assets/", $path)).to_vec(),
            ))
        })
    };
}

static FOREST: [LazyLock<Arc<Image>>; 3] = [
    png!("tile_forest_0.png"),
    png!("tile_forest_1.png"),
    png!("tile_forest_2.png"),
];
static REIMU_PNG: LazyLock<Arc<Image>> = png!("sprites/reimu.png");
static MARISA_PNG: LazyLock<Arc<Image>> = png!("sprites/marisa.png");
static CIRNO_PNG: LazyLock<Arc<Image>> = png!("sprites/cirno.png");
static REMILIA_PNG: LazyLock<Arc<Image>> = png!("sprites/remilia.png");

/// Ground tile for a cell. Neighbours differ so the board does not look
/// stamped, and a cell always gets the same tile.
pub fn ground(x: i32, y: i32) -> Arc<Image> {
    let i = (x * 7 + y * 13 + x * y).rem_euclid(FOREST.len() as i32);
    FOREST[i as usize].clone()
}

/// Standing figure of a class (3:4, feet at the bottom centre), if it has one.
pub fn sprite(class: ClassId) -> Option<Arc<Image>> {
    match class {
        REIMU => Some(REIMU_PNG.clone()),
        MARISA => Some(MARISA_PNG.clone()),
        CIRNO => Some(CIRNO_PNG.clone()),
        REMILIA => Some(REMILIA_PNG.clone()),
        _ => None,
    }
}
