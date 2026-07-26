//! Isometric tactical grid math (#4).
//!
//! Range metrics and AoE shape enumeration. All spellcards use Chebyshev
//! distance (diagonal = 1) by default (`characters.md` §4); Manhattan is
//! available for cards that need it later.

/// A cell on the isometric tactical grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
}

impl Coord {
    pub fn new(x: i32, y: i32) -> Self {
        Coord { x, y }
    }

    /// Returns the single-step neighbour in the given direction, or `None`
    /// if it falls outside `bounds`.
    pub fn step(&self, dx: i32, dy: i32, bounds: (i32, i32)) -> Option<Coord> {
        let nx = self.x + dx;
        let ny = self.y + dy;
        if nx < 0 || ny < 0 || nx >= bounds.0 || ny >= bounds.1 {
            return None;
        }
        Some(Coord { x: nx, y: ny })
    }
}

/// Chebyshev distance: max(|dx|, |dy|). Diagonal = 1.
pub fn chebyshev(a: Coord, b: Coord) -> u32 {
    let dx = (a.x - b.x).unsigned_abs();
    let dy = (a.y - b.y).unsigned_abs();
    dx.max(dy)
}

/// Manhattan distance: |dx| + |dy|.
pub fn manhattan(a: Coord, b: Coord) -> u32 {
    let dx = (a.x - b.x).unsigned_abs();
    let dy = (a.y - b.y).unsigned_abs();
    dx + dy
}

/// AoE shape for a spellcard (`data-model.md` §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AoeShape {
    /// Hits only the target cell.
    Single,
    /// Hits the target + its 4 orthogonal neighbours (cross pattern).
    Cross,
    /// Hits all cells within Chebyshev distance `n` of the target.
    Radius(u32),
}

/// Returns every cell affected by casting a spellcard at `target` with the
/// given AoE shape, filtered to `bounds`.
pub fn aoe_cells(target: Coord, shape: AoeShape, bounds: (i32, i32)) -> Vec<Coord> {
    match shape {
        AoeShape::Single => {
            if in_bounds(target, bounds) {
                vec![target]
            } else {
                vec![]
            }
        }
        AoeShape::Cross => {
            let mut cells = vec![target];
            for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                if let Some(c) = target.step(dx, dy, bounds) {
                    cells.push(c);
                }
            }
            cells
        }
        AoeShape::Radius(n) => {
            let n = n as i32;
            let mut cells = Vec::new();
            for dx in -n..=n {
                for dy in -n..=n {
                    let c = Coord::new(target.x + dx, target.y + dy);
                    if in_bounds(c, bounds) {
                        cells.push(c);
                    }
                }
            }
            cells
        }
    }
}

/// Check if a coordinate is within the grid bounds.
pub fn in_bounds(c: Coord, bounds: (i32, i32)) -> bool {
    c.x >= 0 && c.y >= 0 && c.x < bounds.0 && c.y < bounds.1
}
