//! Geometry of the isometric board: grid cells to board pixels and back
//! (docs/design/isometric-view.md). No gpui types, so it is unit-tested.

/// A board of `width` x `height` cells drawn with 2:1 diamond tiles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Board {
    pub width: i32,
    pub height: i32,
    pub tile_w: f32,
}

impl Board {
    /// The largest board, up to 96 px tiles, that fits the given area.
    pub fn fit(width: u32, height: u32, area_w: f32, area_h: f32) -> Self {
        let span = (width + height).max(1) as f32;
        let tile_w = (area_w * 2.0 / span).min(area_h * 4.0 / span);
        Self {
            width: width as i32,
            height: height as i32,
            tile_w: tile_w.clamp(32.0, 96.0).floor(),
        }
    }

    pub fn tile_h(&self) -> f32 {
        self.tile_w / 2.0
    }

    /// Pixel size of the whole board.
    pub fn size(&self) -> (f32, f32) {
        let span = (self.width + self.height) as f32;
        (span * self.tile_w / 2.0, span * self.tile_h() / 2.0)
    }

    /// Centre of a cell in board pixels.
    pub fn center(&self, x: i32, y: i32) -> (f32, f32) {
        self.middle((x as f32, y as f32))
    }

    /// The same for somebody on the way between cells.
    pub fn middle(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            (x - y + self.height as f32) * self.tile_w / 2.0,
            (x + y + 1.0) * self.tile_h() / 2.0,
        )
    }

    /// The cell whose diamond contains a board pixel.
    pub fn cell_at(&self, px: f32, py: f32) -> Option<(i32, i32)> {
        let u = px / (self.tile_w / 2.0) - self.height as f32;
        let v = py / (self.tile_h() / 2.0);
        let (x, y) = (
            ((v + u) / 2.0).floor() as i32,
            ((v - u) / 2.0).floor() as i32,
        );
        ((0..self.width).contains(&x) && (0..self.height).contains(&y)).then_some((x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: Board = Board {
        width: 12,
        height: 8,
        tile_w: 64.0,
    };

    #[test]
    fn every_diamond_maps_back_to_its_cell() {
        for x in 0..BOARD.width {
            for y in 0..BOARD.height {
                let (cx, cy) = BOARD.center(x, y);
                // The centre and points close to the four corners.
                for (dx, dy) in [
                    (0.0, 0.0),
                    (30.0, 0.0),
                    (-30.0, 0.0),
                    (0.0, 14.0),
                    (0.0, -14.0),
                ] {
                    assert_eq!(BOARD.cell_at(cx + dx, cy + dy), Some((x, y)));
                }
            }
        }
    }

    #[test]
    fn the_bounding_box_corner_is_not_the_cell() {
        let (cx, cy) = BOARD.center(4, 4);
        assert_eq!(BOARD.cell_at(cx + 30.0, cy + 14.0), Some((5, 4)));
        assert_eq!(BOARD.cell_at(cx - 30.0, cy + 14.0), Some((4, 5)));
    }

    #[test]
    fn outside_the_board_is_no_cell() {
        assert_eq!(BOARD.cell_at(0.0, 0.0), None);
        let (w, h) = BOARD.size();
        assert_eq!(BOARD.cell_at(w, h), None);
    }

    #[test]
    fn the_board_fits_its_area() {
        for (w, h) in [(10, 10), (12, 8), (14, 14)] {
            let (bw, bh) = Board::fit(w, h, 1280.0, 440.0).size();
            assert!(bw <= 1280.0 && bh <= 440.0, "{w}x{h}: {bw}x{bh}");
        }
    }
}
