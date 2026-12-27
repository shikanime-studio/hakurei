//! Isometric tactical grid math (#4).
//!
//! Range metrics and AoE shape enumeration. All spellcards use Chebyshev
//! distance (diagonal = 1) by default (`characters.md` §4); Manhattan is
//! available for cards that need it later.

/// A cell on the isometric tactical grid.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AoeShape {
    /// Hits only the target cell.
    Single,
    /// Hits the target + its 4 orthogonal neighbours (cross pattern).
    Cross,
    /// Hits all cells within Chebyshev distance `n` of the target.
    Radius(u32),
    /// A beam of `n` cells that starts next to the caster and runs through the
    /// target cell, at any angle. It has no direction, and so no cells, when
    /// the target is the caster's own cell.
    Beam(u32),
}

impl AoeShape {
    /// Every cell this AoE shape affects when cast from `origin`, bounded by
    /// `bounds`.
    pub fn cells(self, origin: Coord, target: Coord, bounds: (i32, i32)) -> Vec<Coord> {
        aoe_cells(origin, target, self, bounds)
    }
}

/// Returns every cell affected by casting a spellcard from `origin` at `target`
/// with the given AoE shape, filtered to `bounds`. Only beams depend on
/// `origin`.
pub fn aoe_cells(origin: Coord, target: Coord, shape: AoeShape, bounds: (i32, i32)) -> Vec<Coord> {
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
        AoeShape::Beam(length) => {
            let (dx, dy) = (target.x - origin.x, target.y - origin.y);
            let steps = dx.abs().max(dy.abs());
            if steps == 0 {
                return vec![];
            }
            // Integer rounding to the nearest cell, halves away from zero, so
            // the beam is mirror-symmetric and the same on every machine.
            let along = |d: i32, i: i32| (2 * d.abs() * i + steps) / (2 * steps) * d.signum();
            (1..=length as i32)
                .map(|i| Coord::new(origin.x + along(dx, i), origin.y + along(dy, i)))
                .take_while(|c| in_bounds(*c, bounds))
                .collect()
        }
    }
}

/// Check if a coordinate is within the grid bounds.
pub fn in_bounds(c: Coord, bounds: (i32, i32)) -> bool {
    c.x >= 0 && c.y >= 0 && c.x < bounds.0 && c.y < bounds.1
}

/// The 8 single-step directions (Chebyshev adjacency — diagonal = 1).
const NEIGHBOURS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Breadth-first search from `start` over empty cells, bounded by `max_steps`.
///
/// Returns every cell reachable within `max_steps` Chebyshev steps (including
/// `start` itself), plus the parent map needed to reconstruct paths. A cell is
/// traversable when `occupied(cell)` is false; `start` is always included.
pub fn reachable_cells(
    start: Coord,
    max_steps: u32,
    occupied: impl Fn(Coord) -> bool,
    bounds: (i32, i32),
) -> Vec<Coord> {
    let mut seen = std::collections::HashMap::new();
    let mut queue = std::collections::VecDeque::new();
    seen.insert(start, 0u32);
    queue.push_back(start);

    while let Some(cell) = queue.pop_front() {
        let depth = seen[&cell];
        if depth >= max_steps {
            continue;
        }
        for (dx, dy) in NEIGHBOURS {
            let next = Coord::new(cell.x + dx, cell.y + dy);
            if !in_bounds(next, bounds) || seen.contains_key(&next) {
                continue;
            }
            if next != start && occupied(next) {
                continue;
            }
            seen.insert(next, depth + 1);
            queue.push_back(next);
        }
    }

    let mut cells: Vec<Coord> = seen.keys().copied().collect();
    cells.sort_by_key(|c| (c.y, c.x));
    cells
}

/// BFS shortest path from `start` to `goal` over empty cells.
///
/// Each step costs 1 MP; the returned path starts at the first cell after
/// `start` and ends at `goal` (or `None` when no path within `max_steps`
/// exists, the goal is occupied, or start == goal). Diagonal steps are
/// allowed (Chebyshev movement).
pub fn pathfind(
    start: Coord,
    goal: Coord,
    max_steps: u32,
    occupied: impl Fn(Coord) -> bool,
    bounds: (i32, i32),
) -> Option<Vec<Coord>> {
    if start == goal {
        return Some(vec![]);
    }
    if !in_bounds(goal, bounds) || occupied(goal) {
        return None;
    }

    let mut parent = std::collections::HashMap::new();
    let mut dist = std::collections::HashMap::new();
    let mut queue = std::collections::VecDeque::new();
    dist.insert(start, 0u32);
    queue.push_back(start);

    while let Some(cell) = queue.pop_front() {
        let depth = dist[&cell];
        if depth >= max_steps {
            continue;
        }
        for (dx, dy) in NEIGHBOURS {
            let next = Coord::new(cell.x + dx, cell.y + dy);
            if !in_bounds(next, bounds) || dist.contains_key(&next) {
                continue;
            }
            if next != start && occupied(next) {
                continue;
            }
            dist.insert(next, depth + 1);
            parent.insert(next, cell);
            if next == goal {
                let mut path = vec![goal];
                let mut cur = goal;
                while let Some(prev) = parent.get(&cur) {
                    path.push(*prev);
                    cur = *prev;
                }
                path.reverse();
                path.remove(0); // drop start
                return Some(path);
            }
            queue.push_back(next);
        }
    }
    None
}
