//! The land of Gensokyo: one map from the shrine to the river of the dead.
//!
//! The grounds of the zones are drawn by hand. The country between them grows
//! from a fixed seed, and roads join the zones through it. Server and client
//! each grow their own copy, so everything here is integer arithmetic: they
//! have to agree on every cell.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::OnceLock;

use hakurei_core::world::grid::Coord;

use crate::zones::{Place, SHRINE_CELL, Terrain, Zone, find_zone, zones};

const WIDTH: i32 = 190;
const HEIGHT: i32 = 160;
/// The barrier around Gensokyo: this many cells from the edge nothing is open.
const BARRIER: i32 = 5;

const NEIGHBOURS: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// What grows between the places of a region.
struct Wilds {
    /// What stands in the way.
    solid: Terrain,
    /// How much of the country is a thicket, of 256.
    thickets: i32,
    /// How many of 256 other cells have a single tree or rock.
    scattered: u32,
    flowers: u32,
    /// How much of the country is under water, of 256.
    water: i32,
}

fn wilds(zone: &str) -> Wilds {
    let wild = |solid, thickets, scattered, flowers, water| Wilds {
        solid,
        thickets,
        scattered,
        flowers,
        water,
    };
    use Terrain::{Bamboo, Rock, Tree};
    match zone {
        "human_village" => wild(Tree, 60, 8, 22, 40),
        "forest_of_magic" => wild(Tree, 125, 34, 6, 30),
        "misty_lake" => wild(Tree, 80, 12, 14, 105),
        "scarlet_devil_mansion" => wild(Tree, 95, 14, 26, 60),
        "youkai_mountain" => wild(Rock, 115, 16, 6, 60),
        "bamboo_forest" => wild(Bamboo, 125, 38, 4, 20),
        "netherworld" => wild(Rock, 80, 10, 26, 0),
        "former_hell" => wild(Rock, 110, 18, 0, 70),
        "muenzuka" => wild(Tree, 60, 8, 70, 80),
        _ => wild(Tree, 90, 14, 16, 30),
    }
}

/// Every cell of Gensokyo.
pub struct Land {
    terrain: Vec<Terrain>,
    /// Index into [`zones`].
    zone: Vec<u8>,
}

/// The one land there is, grown when it is first needed.
pub fn land() -> &'static Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    LAND.get_or_init(Land::grow)
}

impl Land {
    /// Width and height in cells.
    pub fn size(&self) -> (i32, i32) {
        (WIDTH, HEIGHT)
    }

    /// What covers a cell. Beyond the barrier the country goes on, but nobody
    /// can walk there.
    pub fn terrain(&self, cell: Coord) -> Terrain {
        match index(cell) {
            Some(i) => self.terrain[i],
            None => wilds(self.zone(cell).id).solid,
        }
    }

    /// The region a cell belongs to.
    pub fn zone(&self, cell: Coord) -> &'static Zone {
        let inside = Coord::new(cell.x.clamp(0, WIDTH - 1), cell.y.clamp(0, HEIGHT - 1));
        let i = index(inside).expect("the cell is inside");
        &zones()[self.zone[i] as usize]
    }

    pub fn walkable(&self, cell: Coord) -> bool {
        self.terrain(cell).walkable()
    }

    /// The place a player on `cell` can use.
    pub fn place_at(&self, cell: Coord) -> Option<&'static Place> {
        self.zone(cell).place_at(cell)
    }

    /// The cells to step on from `from` to `to`, without `from` itself, if
    /// there are at most `most`. Roads are a little faster than the country, so
    /// long ways follow them.
    pub fn path(&self, from: Coord, to: Coord, most: u32) -> Option<Vec<Coord>> {
        if !self.walkable(to) || steps(from, to) > most {
            return None;
        }
        let near = |cell: Coord| steps(from, cell) <= most;
        let cost = |cell: Coord| match self.terrain(cell) {
            Terrain::Path | Terrain::Floor => Some(ON_ROAD),
            t if t.walkable() && near(cell) => Some(ON_ROAD + 2),
            _ => None,
        };
        way(from, to, cost).filter(|path| path.len() as u32 <= most)
    }

    fn grow() -> Self {
        let cells = || (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| Coord::new(x, y)));
        let zone: Vec<u8> = cells().map(nearest).collect();
        let terrain = cells()
            .zip(&zone)
            .map(|(cell, zone)| cover(&zones()[*zone as usize], cell))
            .collect();
        let mut land = Self { terrain, zone };
        for zone in zones() {
            // Each road once.
            for road in zone.roads.iter().filter(|road| road.to > zone.id) {
                land.build_road(zone, road.gate, road.to);
            }
        }
        land.close_pockets();
        land
    }

    /// Lead a road from a gate of `from` to the gate that `to` has for it.
    fn build_road(&mut self, from: &Zone, gate: (i32, i32), to: &str) {
        let to = find_zone(to).expect("roads lead to zones");
        let back = to.roads.iter().find(|road| road.to == from.id);
        let (start, end) = (
            from.cell(gate),
            to.cell(back.expect("roads lead both ways").gate),
        );
        let cost = |cell: Coord| {
            if cell == end {
                return Some(1);
            }
            if edge(cell) <= BARRIER + 1 || zones().iter().any(|z| z.ground_at(cell).is_some()) {
                return None;
            }
            // Bends come from the noise. Roads that meet share their way.
            Some(match self.terrain(cell) {
                Terrain::Path | Terrain::Floor => 6,
                Terrain::Water => 60 + noise(cell, 6, 5) as u32 / 8,
                _ => 10 + noise(cell, 6, 5) as u32 / 8,
            })
        };
        let way = way(start, end, cost).expect("the country has room for a road");
        for cell in way {
            // Wide enough that a diagonal part has no gaps.
            let beside = [(0, 0), (1, 0), (0, 1)];
            for cell in beside.map(|(x, y)| Coord::new(cell.x + x, cell.y + y)) {
                if zones().iter().any(|z| z.ground_at(cell).is_some()) {
                    continue;
                }
                let i = index(cell).expect("roads stay inside");
                self.terrain[i] = match self.terrain[i] {
                    Terrain::Water | Terrain::Floor => Terrain::Floor,
                    _ => Terrain::Path,
                };
            }
        }
    }

    /// Fill the open cells that nobody can walk to.
    fn close_pockets(&mut self) {
        let mut reached = vec![false; self.terrain.len()];
        let mut todo = vec![SHRINE_CELL];
        while let Some(cell) = todo.pop() {
            let Some(i) = index(cell).filter(|i| self.terrain[*i].walkable()) else {
                continue;
            };
            if !std::mem::replace(&mut reached[i], true) {
                todo.extend(NEIGHBOURS.map(|(x, y)| Coord::new(cell.x + x, cell.y + y)));
            }
        }
        for (i, reached) in reached.into_iter().enumerate() {
            if self.terrain[i].walkable() && !reached {
                self.terrain[i] = wilds(zones()[self.zone[i] as usize].id).solid;
            }
        }
    }
}

fn index(cell: Coord) -> Option<usize> {
    let inside = (0..WIDTH).contains(&cell.x) && (0..HEIGHT).contains(&cell.y);
    inside.then(|| (cell.y * WIDTH + cell.x) as usize)
}

/// How far a cell is from the edge of the land.
fn edge(cell: Coord) -> i32 {
    let (x, y) = (cell.x, cell.y);
    x.min(y).min(WIDTH - 1 - x).min(HEIGHT - 1 - y)
}

/// Steps between two cells with nothing in the way.
fn steps(a: Coord, b: Coord) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

/// How far a cell is from the ground of a zone.
fn distance(zone: &Zone, cell: Coord) -> (i32, i32) {
    let (width, height) = zone.size();
    let beside =
        |at: i32, start: i32, length: i32| (start - at).max(at - start - length + 1).max(0);
    (
        beside(cell.x, zone.origin.0, width),
        beside(cell.y, zone.origin.1, height),
    )
}

/// The zone with the nearest ground. The noise makes the borders wind.
fn nearest(cell: Coord) -> u8 {
    let far = |i: &usize| {
        let (x, y) = distance(&zones()[*i], cell);
        if (x, y) == (0, 0) {
            return -1;
        }
        let bend = noise(cell, 13, 100 + *i as u32) - 128;
        ((x * x + y * y) * 16).isqrt() * 10 + bend * 3
    };
    (0..zones().len()).min_by_key(far).expect("there are zones") as u8
}

/// What covers a cell before the roads are built.
fn cover(zone: &Zone, cell: Coord) -> Terrain {
    let (width, height) = zone.size();
    let (x, y) = (cell.x - zone.origin.0, cell.y - zone.origin.1);
    let rim = x == 0 || y == 0 || x == width - 1 || y == height - 1;
    match zone.ground_at(cell) {
        // The hedge around a ground gives way to the country.
        Some(Terrain::Tree | Terrain::Bamboo | Terrain::Rock) if rim => {}
        Some(terrain) => return terrain,
        None => {}
    }
    let wild = wilds(zone.id);
    let edge = edge(cell);
    if edge <= BARRIER {
        return wild.solid;
    }
    // Denser and drier towards the barrier.
    let thickets = wild.thickets + (16 - edge).max(0) * 14;
    let relief = (noise(cell, 9, 1) * 3 + noise(cell, 4, 2) * 2) / 5;
    let wet = (noise(cell, 15, 3) * 3 + noise(cell, 5, 4)) / 4 + (16 - edge).max(0) * 9;
    let luck = hash(cell.x, cell.y, 6) % 256;
    if wet < 60 + wild.water / 2 && wild.water > 0 {
        Terrain::Water
    } else if relief < 60 + thickets / 2 || luck < wild.scattered {
        wild.solid
    } else if luck < wild.scattered + wild.flowers {
        Terrain::Flowers
    } else {
        Terrain::Grass
    }
}

fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = seed.wrapping_mul(0x9e37_79b9);
    for part in [x as u32, y as u32] {
        h = (h ^ part).wrapping_mul(0x85eb_ca6b);
        h ^= h >> 13;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 16;
    }
    h
}

/// Smooth noise from 0 to 255 with hills about `size` cells wide.
fn noise(cell: Coord, size: i32, seed: u32) -> i32 {
    let (x, y) = (cell.x.div_euclid(size), cell.y.div_euclid(size));
    // Ease in and out, so that no grid shows.
    let ease = |at: i32| {
        let t = at.rem_euclid(size) * 256 / size;
        t * t * (768 - 2 * t) / 65536
    };
    let (right, down) = (ease(cell.x), ease(cell.y));
    let corner = |dx, dy| (hash(x + dx, y + dy, seed) % 256) as i32;
    let row = |dy| corner(0, dy) * (256 - right) + corner(1, dy) * right;
    (row(0) * (256 - down) + row(1) * down) / 65536
}

/// What a step along a road costs; no step costs less.
const ON_ROAD: u32 = 6;

/// The cheapest way from `from` to `to`, without `from`. `cost` says what
/// stepping on a cell costs, or that nobody can.
fn way(from: Coord, to: Coord, cost: impl Fn(Coord) -> Option<u32>) -> Option<Vec<Coord>> {
    let goal = index(to)?;
    let start = index(from)?;
    let cells = ((WIDTH * HEIGHT) as u32) as usize;
    let mut best = vec![u32::MAX; cells];
    let mut before = vec![usize::MAX; cells];
    let at = |i: usize| Coord::new(i as i32 % WIDTH, i as i32 / WIDTH);
    // Diagonal steps cost a little more, so that ways run straight.
    let ahead = |cell: Coord| {
        let (x, y) = (
            (cell.x - to.x).unsigned_abs(),
            (cell.y - to.y).unsigned_abs(),
        );
        x.max(y) * 10 + x.min(y) * 3
    };
    let mut open = BinaryHeap::from([Reverse((0, start))]);
    best[start] = 0;
    while let Some(Reverse((_, i))) = open.pop() {
        if i == goal {
            let mut path = Vec::new();
            let mut i = goal;
            while i != start {
                path.push(at(i));
                i = before[i];
            }
            path.reverse();
            return Some(path);
        }
        let cell = at(i);
        for (x, y) in NEIGHBOURS {
            let next = Coord::new(cell.x + x, cell.y + y);
            let (Some(n), Some(cost)) = (index(next), cost(next)) else {
                continue;
            };
            let step = if x != 0 && y != 0 { 13 } else { 10 };
            let total = best[i] + cost * step / ON_ROAD;
            if total < best[n] {
                best[n] = total;
                before[n] = i;
                open.push(Reverse((total + ahead(next), n)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells() -> impl Iterator<Item = Coord> {
        (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| Coord::new(x, y)))
    }

    #[test]
    fn every_place_can_be_reached_on_foot() {
        let land = land();
        assert_eq!(land.zone(SHRINE_CELL).id, crate::ZONE_SHRINE);
        assert!(land.walkable(SHRINE_CELL));
        for zone in zones() {
            assert!(land.walkable(zone.entrance()), "{}", zone.id);
            for place in zone.places {
                let at = zone.cell(place.pos);
                let reached = NEIGHBOURS
                    .map(|(x, y)| Coord::new(at.x + x, at.y + y))
                    .into_iter()
                    .filter(|c| land.place_at(*c).is_some_and(|p| p.id == place.id))
                    .any(|c| land.path(SHRINE_CELL, c, (WIDTH * HEIGHT) as u32).is_some());
                assert!(reached, "nobody can walk to {}", place.id);
            }
        }
    }

    #[test]
    fn open_ground_stays_as_it_was_drawn() {
        for zone in zones() {
            for cell in cells() {
                if let Some(ground) = zone.ground_at(cell).filter(|t| t.walkable()) {
                    assert_eq!(land().terrain(cell), ground, "{} {cell:?}", zone.id);
                    assert_eq!(land().zone(cell).id, zone.id);
                }
            }
        }
    }

    #[test]
    fn nobody_leaves_gensokyo() {
        for cell in cells().filter(|c| edge(*c) <= BARRIER) {
            assert!(!land().walkable(cell), "{cell:?}");
        }
        for (x, y) in [(-1, 5), (WIDTH, 5), (i32::MIN, i32::MAX)] {
            assert!(!land().walkable(Coord::new(x, y)));
        }
    }

    /// Saved positions and other versions of the game rely on it. When this
    /// fails, a change moved the country: that is allowed, but players may be
    /// brought to the entrance of their zone.
    #[test]
    fn the_land_is_always_the_same() {
        let sum = land()
            .terrain
            .iter()
            .fold(0u32, |sum, t| sum.wrapping_mul(31).wrapping_add(*t as u32));
        assert_eq!(sum, 2358521643);
    }
}
