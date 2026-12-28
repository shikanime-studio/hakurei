//! How high the land lies. The rules know nothing of it: they have flat cells.
//! It is only shown, and it is the same in every client.
//!
//! The land never rises so steeply towards the viewer that it hides what is
//! behind it. So every point of the window shows one point of the land.

use std::sync::OnceLock;

use hakurei_content::{Terrain, land};
use hakurei_core::world::grid::Coord;

use crate::danmaku::noise;

/// The most that a cell rises above the one behind it, and falls below it, in
/// map units. A cell is 16 units high on the screen.
const RISE: f32 = 10.0;
const FALL: f32 = 30.0;
/// Even ground for this many cells around water and buildings.
const EVEN: f32 = 5.0;

struct Relief {
    high: Vec<f32>,
    /// How much light reaches a cell past the hills beside it, up to 1.
    lit: Vec<f32>,
    most: f32,
}

fn relief() -> &'static Relief {
    static RELIEF: OnceLock<Relief> = OnceLock::new();
    RELIEF.get_or_init(Relief::raise)
}

fn size() -> (i32, i32) {
    land().size()
}

fn index(x: i32, y: i32) -> usize {
    let (wide, high) = size();
    (y.clamp(0, high - 1) * wide + x.clamp(0, wide - 1)) as usize
}

fn cells() -> impl Iterator<Item = (i32, i32)> {
    let (wide, high) = size();
    (0..high).flat_map(move |y| (0..wide).map(move |x| (x, y)))
}

/// How high a region lies.
fn plateau(zone: &str) -> f32 {
    match zone {
        "youkai_mountain" => 190.0,
        "netherworld" => 80.0,
        "former_hell" => 40.0,
        "scarlet_devil_mansion" => 50.0,
        "hakurei_shrine" => 80.0,
        "bamboo_forest" => 20.0,
        _ => 0.0,
    }
}

/// How high the hills of a region are.
fn hills(zone: &str) -> f32 {
    match zone {
        "youkai_mountain" => 190.0,
        "former_hell" => 150.0,
        "netherworld" | "hakurei_shrine" => 130.0,
        "human_village" | "misty_lake" => 80.0,
        _ => 110.0,
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number from 0 to 1 that changes over about `wide` cells.
fn swell(x: i32, y: i32, wide: f32, salt: u32) -> f32 {
    let (x, y) = (x as f32 / wide, y as f32 / wide);
    let at = |dx: u32, dy: u32| noise(x as u32 + dx + (y as u32 + dy) * 271, salt);
    let (u, v) = (smooth(x.fract()), smooth(y.fract()));
    let row = |dy| at(0, dy) * (1.0 - u) + at(1, dy) * u;
    row(0) * (1.0 - v) + row(1) * v
}

/// The mean of the cells within `far`, along both axes.
fn blurred(from: &[f32], far: i32) -> Vec<f32> {
    let along = |from: &[f32], dx: i32, dy: i32| -> Vec<f32> {
        cells()
            .map(|(x, y)| {
                let sum: f32 = (-far..=far)
                    .map(|i| from[index(x + dx * i, y + dy * i)])
                    .sum();
                sum / (far * 2 + 1) as f32
            })
            .collect()
    };
    along(&along(from, 1, 0), 0, 1)
}

impl Relief {
    fn raise() -> Self {
        let land = land();
        let at = |(x, y): (i32, i32)| Coord::new(x, y);
        let of = |what: fn(&str) -> f32| -> Vec<f32> {
            let flat: Vec<_> = cells().map(|c| what(land.zone(at(c)).id)).collect();
            blurred(&blurred(&flat, 6), 5)
        };
        let (base, hills) = (of(plateau), of(hills));

        // Cells to the next one that has to be even.
        let even = |c| {
            matches!(
                land.terrain(at(c)),
                Terrain::Water | Terrain::Floor | Terrain::Wall | Terrain::Place
            )
        };
        let mut far: Vec<f32> = cells()
            .map(|c| if even(c) { 0.0 } else { EVEN + 1.0 })
            .collect();
        for _ in 0..EVEN as i32 + 1 {
            for (x, y) in cells() {
                let near = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .map(|(dx, dy)| far[index(x + dx, y + dy)] + 1.0);
                let here = &mut far[index(x, y)];
                *here = near.into_iter().fold(*here, f32::min);
            }
        }

        let mut high: Vec<f32> = cells()
            .map(|(x, y)| {
                let i = index(x, y);
                let hill = swell(x, y, 8.0, 31) * 0.8 + swell(x, y, 3.7, 32) * 0.2;
                let hill = ((hill - 0.22) / 0.6).clamp(0.0, 1.0);
                base[i] + hill * hills[i] * smooth(far[i] / EVEN)
            })
            .collect();
        // Take off what is too steep, and what makes a building uneven.
        let halls = buildings();
        for _ in 0..24 {
            for (x, y) in cells() {
                let mut here = high[index(x, y)];
                for (dx, dy) in [(1, 0), (0, 1)] {
                    here = here.min(high[index(x - dx, y - dy)] + RISE);
                    here = here.min(high[index(x + dx, y + dy)] + FALL);
                }
                high[index(x, y)] = here;
            }
            for hall in &halls {
                let low = hall.iter().map(|i| high[*i]).fold(f32::MAX, f32::min);
                for i in hall {
                    high[*i] = low;
                }
            }
        }
        // The sun stands low, over the lower x.
        let lit = cells()
            .map(|(x, y)| {
                let here = high[index(x, y)];
                let over = (1..9)
                    .map(|i| high[index(x - i, y)] - here - i as f32 * 9.0)
                    .fold(0.0, f32::max);
                1.0 - (over / 26.0).min(1.0)
            })
            .collect();
        let most = high.iter().copied().fold(0.0, f32::max);
        Self { high, lit, most }
    }
}

/// The cells of each building, with the floor in it and one cell around it.
fn buildings() -> Vec<Vec<usize>> {
    let built = |x, y| {
        matches!(
            land().terrain(Coord::new(x, y)),
            Terrain::Wall | Terrain::Floor
        )
    };
    let wall = |x, y| land().terrain(Coord::new(x, y)) == Terrain::Wall;
    let mut seen = vec![false; cells().count()];
    let mut halls = Vec::new();
    for start in cells() {
        if seen[index(start.0, start.1)] || !built(start.0, start.1) {
            continue;
        }
        seen[index(start.0, start.1)] = true;
        let mut all = vec![start];
        let mut next = 0;
        while let Some((x, y)) = all.get(next).copied() {
            next += 1;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (x, y) = (x + dx, y + dy);
                if built(x, y) && !seen[index(x, y)] {
                    seen[index(x, y)] = true;
                    all.push((x, y));
                }
            }
        }
        // A bridge has no walls. It follows its banks.
        if all.iter().any(|(x, y)| wall(*x, *y)) {
            let around =
                |(x, y): (i32, i32)| (0..9).map(move |i| index(x + i % 3 - 1, y + i / 3 - 1));
            halls.push(all.into_iter().flat_map(around).collect());
        }
    }
    halls
}

/// The cells around a point, the nearest the most, so that no edge shows.
fn between(of: &[f32], (x, y): (f32, f32)) -> f32 {
    let weights = |f: f32| {
        let (a, b) = (0.5 - f, 0.5 + f);
        [a * a / 2.0, 0.75 - f * f, b * b / 2.0]
    };
    let (cx, cy) = (x.round(), y.round());
    let (across, down) = (weights(x - cx), weights(y - cy));
    let mut sum = 0.0;
    for (j, v) in down.iter().enumerate() {
        for (i, u) in across.iter().enumerate() {
            sum += of[index(cx as i32 + i as i32 - 1, cy as i32 + j as i32 - 1)] * u * v;
        }
    }
    sum
}

/// Ground that is made even for a duel: its first cell and its size in cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Arena {
    pub first: Coord,
    pub size: (i32, i32),
}

impl Arena {
    /// How many cells a point lies outside of it.
    pub fn outside(&self, (x, y): (f32, f32)) -> f32 {
        let over = |v: f32, first: i32, size: i32| {
            let (low, high) = (first as f32 - 0.5, (first + size) as f32 - 0.5);
            (low - v).max(v - high).max(0.0)
        };
        let x = over(x, self.first.x, self.size.0);
        x.hypot(over(y, self.first.y, self.size.1))
    }

    /// How high it lies: as the land in its middle does.
    fn level(&self) -> f32 {
        let middle = |first: i32, size: i32| first as f32 + (size - 1) as f32 / 2.0;
        let x = middle(self.first.x, self.size.0);
        between(&relief().high, (x, middle(self.first.y, self.size.1)))
    }
}

/// Height of a point of the land in map units.
pub fn height(at: (f32, f32), arena: Option<Arena>) -> f32 {
    let high = between(&relief().high, at);
    match arena {
        Some(arena) => {
            let level = arena.level();
            level + (high - level) * smooth((arena.outside(at) - 0.6) / 6.0)
        }
        None => high,
    }
}

/// How much sunlight reaches a point past the hills, from 0 to 1.
pub fn sunlight(at: (f32, f32)) -> f32 {
    between(&relief().lit, at)
}

/// Height of the highest hill.
pub fn most() -> f32 {
    relief().most
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_hides_behind_a_hill() {
        for (x, y) in cells() {
            let (x, y) = (x as f32, y as f32);
            // One step straight down the screen is 16 units for each half cell.
            let rise = height((x + 0.5, y + 0.5), None) - height((x, y), None);
            assert!(rise < 13.0, "{rise} at {x} {y}");
        }
    }

    #[test]
    fn buildings_stand_even() {
        for (x, y) in cells() {
            let wall = |x, y| land().terrain(Coord::new(x, y)) == Terrain::Wall;
            if wall(x, y) && wall(x + 1, y) {
                let (a, b) = ((x as f32, y as f32), (x as f32 + 1.0, y as f32));
                assert!((height(a, None) - height(b, None)).abs() < 1.5, "{x} {y}");
            }
        }
    }

    #[test]
    fn a_duel_has_even_ground() {
        let arena = Arena {
            first: Coord::new(60, 40),
            size: (10, 10),
        };
        let at = |x, y| height((x, y), Some(arena));
        assert_eq!(at(60.0, 40.0), at(69.0, 49.0));
        assert_eq!(at(60.0, 49.0), at(64.0, 45.0));
    }
}
