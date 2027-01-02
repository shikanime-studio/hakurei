//! The ground of the land as one painted surface: grass, roads, water and decks
//! with round and uneven edges, so that nobody sees the cells it is made of.
//!
//! It is painted by the client itself, in square pieces of [`SIZE`] map units,
//! away from the thread that draws. A piece is kept while it is near.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use gpui::{App, Bounds, Pixels, RenderImage, Window, point, px, size};
use hakurei_core::world::grid::Coord;
use image::{Rgba, RgbaImage};

use crate::relief::{self, Arena};
use crate::zone_art::soil;

/// Side of a piece in map units, and the pixels for each of them.
const SIZE: i32 = 256;
const FINE: i32 = 2;
/// Units that a piece reaches under its neighbours, so that no seams show.
const LAP: i32 = 1;
/// How much of a reflection the water lets through.
const CLEAR: f32 = 0.80;
/// Pieces kept. About half of them are in the window.
const KEPT: usize = 72;

/// What covers a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cover {
    Grass,
    Rock,
    Road,
    Water,
    /// A wooden floor on the ground. Its planks lie across the x axis or not.
    Deck,
    /// Planks over water, for a way along x or along y.
    BridgeX,
    BridgeY,
}

/// A cell of the ground and its colours.
#[derive(Clone, Copy)]
pub struct Soil {
    pub cover: Cover,
    pub grass: u32,
    pub road: u32,
    pub water: u32,
    pub deck: u32,
    pub rock: u32,
}

/// Open ground for a duel.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Clearing {
    pub arena: Arena,
    pub cover: Cover,
}

impl Clearing {
    fn holds(&self, cell: Coord) -> bool {
        self.arena.outside((cell.x as f32, cell.y as f32)) < 1.0
    }
}

type Color = [f32; 3];

fn color(of: u32) -> Color {
    let [_, r, g, b] = of.to_be_bytes();
    [r, g, b].map(f32::from)
}

fn blend(a: Color, b: Color, part: f32) -> Color {
    let part = part.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part)
}

fn bright(c: Color, by: f32) -> Color {
    c.map(|v| v * by)
}

fn step(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number from 0 to 1 that changes smoothly, about once for each unit.
fn value(x: f32, y: f32, salt: u32) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let at = |dx: i32, dy: i32| {
        let mixed = (left as i32 + dx) as u32;
        let mixed = mixed.wrapping_mul(0x9e37_79b1)
            ^ ((top as i32 + dy) as u32).wrapping_mul(0x85eb_ca6b)
            ^ salt.wrapping_mul(0xc2b2_ae35);
        let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
        ((mixed ^ (mixed >> 13)) & 0xffff) as f32 / 65535.0
    };
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - left), ease(y - top));
    let row = |dy| at(0, dy) * (1.0 - u) + at(1, dy) * u;
    row(0) * (1.0 - v) + row(1) * v
}

/// How much of each cover there is at a point, and its colours.
#[derive(Clone, Copy, Default)]
struct Mix {
    water: f32,
    road: f32,
    deck: f32,
    rock: f32,
    colors: [Color; 5],
}

/// How the land lies at a point.
#[derive(Clone, Copy)]
struct Hill {
    high: f32,
    /// How steeply it falls towards the viewer, in units for each cell.
    fall: f32,
    /// How far it is turned to the sun, or away from it below 0.
    turned: f32,
    sun: f32,
}

/// The heights around a piece, looked up before it is painted.
struct Heights {
    from: (i32, i32),
    wide: usize,
    high: Vec<f32>,
    sun: Vec<f32>,
}

impl Heights {
    /// Units between two of them.
    const STEP: i32 = 4;

    /// For all ground from `from` on that is `size` large.
    fn new(from: (i32, i32), size: (i32, i32), clearing: Option<Clearing>) -> Self {
        let (wide, tall) = (size.0 / Self::STEP + 2, size.1 / Self::STEP + 2);
        let arena = clearing.map(|c| c.arena);
        let (high, sun) = (0..tall)
            .flat_map(|j| (0..wide).map(move |i| (i * Self::STEP, j * Self::STEP)))
            .map(|(x, y)| cell_at((from.0 + x) as f32, (from.1 + y) as f32))
            .map(|at| (relief::height(at, arena), relief::sunlight(at)))
            .unzip();
        Self {
            from,
            wide: wide as usize,
            high,
            sun,
        }
    }

    fn at(&self, left: f32, top: f32) -> f32 {
        self.between(&self.high, left, top)
    }

    fn between(&self, values: &[f32], left: f32, top: f32) -> f32 {
        let of = |v: f32, from: i32, most: usize| {
            let v = ((v - from as f32) / Self::STEP as f32).clamp(0.0, most as f32 - 1.001);
            (v as usize, v.fract())
        };
        let (i, u) = of(left, self.from.0, self.wide);
        let (j, v) = of(top, self.from.1, self.high.len() / self.wide);
        let row = |j: usize| {
            let row = &values[j * self.wide + i..];
            row[0] * (1.0 - u) + row[1] * u
        };
        row(j) * (1.0 - v) + row(j + 1) * v
    }

    /// Where the ground is that shows at `top`. The ground shows further down
    /// the further down it is, so half of what is left can go at each step.
    fn first(&self, left: f32, top: f32) -> f32 {
        let (mut low, mut high) = (top - 8.0, top + relief::most() + 8.0);
        for _ in 0..12 {
            let middle = (low + high) / 2.0;
            if middle - self.at(left, middle) < top {
                low = middle;
            } else {
                high = middle;
            }
        }
        (low + high) / 2.0
    }

    /// Where the ground is that shows at `top`, near `guess`.
    fn ground(&self, left: f32, top: f32, mut guess: f32) -> f32 {
        for _ in 0..2 {
            let miss = guess - self.at(left, guess) - top;
            let fall = 1.0 - (self.at(left, guess + 3.0) - self.at(left, guess - 3.0)) / 6.0;
            guess -= miss / fall.max(0.25);
        }
        guess
    }

    fn hill(&self, left: f32, top: f32) -> Hill {
        // One cell along x is 32 units to the right and 16 down.
        let along = |dx: f32, dy: f32| {
            self.at(left + dx * 16.0, top + dy * 8.0) - self.at(left - dx * 16.0, top - dy * 8.0)
        };
        let (x, y) = (along(1.0, 1.0), along(-1.0, 1.0));
        Hill {
            high: self.at(left, top),
            fall: -(x + y),
            turned: ((x + y * 0.15) * 0.036).clamp(-0.34, 0.5),
            sun: self.between(&self.sun, left, top),
        }
    }
}

/// The position in cells of a point of the flat map.
pub fn cell_at(left: f32, top: f32) -> (f32, f32) {
    let (x, y) = (left / 32.0, top / 16.0);
    ((x + y) / 2.0, (y - x) / 2.0)
}

struct Cell {
    mix: Mix,
    /// Planks lie along x.
    planks_x: bool,
}

/// The cells around a piece.
struct Patch {
    from: (i32, i32),
    wide: i32,
    cells: Vec<Cell>,
}

impl Patch {
    fn new(from: (i32, i32), to: (i32, i32), clearing: Option<Clearing>) -> Self {
        let cells = (from.1..=to.1)
            .flat_map(|y| (from.0..=to.0).map(move |x| Coord::new(x, y)))
            .map(|cell| {
                let mut soil = soil(cell);
                if let Some(c) = clearing.filter(|c| c.holds(cell)) {
                    soil.cover = c.cover;
                }
                let of = |yes: bool| f32::from(u8::from(yes));
                let bridge = matches!(soil.cover, Cover::BridgeX | Cover::BridgeY);
                // A bridge begins on the land.
                let head = soil.cover == Cover::Road && clearing.is_none_or(|c| !c.holds(cell));
                let beside = |x, y| crate::zone_art::soil(Coord::new(cell.x + x, cell.y + y)).cover;
                let along_x = head && [1, -1].iter().any(|d| beside(*d, 0) == Cover::BridgeX);
                let along_y = head && [1, -1].iter().any(|d| beside(0, *d) == Cover::BridgeY);
                Cell {
                    mix: Mix {
                        water: of(soil.cover == Cover::Water || bridge),
                        road: of(matches!(soil.cover, Cover::Road | Cover::Deck)),
                        deck: of(soil.cover == Cover::Deck || bridge || along_x || along_y),
                        rock: of(soil.cover == Cover::Rock),
                        colors: [soil.grass, soil.road, soil.water, soil.deck, soil.rock]
                            .map(color),
                    },
                    planks_x: soil.cover != Cover::BridgeX && !along_x,
                }
            })
            .collect();
        Self {
            from,
            wide: to.0 - from.0 + 1,
            cells,
        }
    }

    fn cell(&self, x: i32, y: i32) -> &Cell {
        let high = self.cells.len() as i32 / self.wide;
        let x = (x - self.from.0).clamp(0, self.wide - 1);
        let y = (y - self.from.1).clamp(0, high - 1);
        &self.cells[(y * self.wide + x) as usize]
    }

    /// Add up the cells around a point. The nearest counts the most.
    /// `sharp` cells keep more of their corners.
    fn sum<T>(
        &self,
        (x, y): (f32, f32),
        sharp: f32,
        start: T,
        mut add: impl FnMut(&mut T, &Mix, f32),
    ) -> T {
        let weights = |f: f32| {
            let side = 0.5 - (0.5 - f.abs()) * sharp;
            let f = side.max(0.0) * f.signum();
            let (a, b) = (0.5 - f, 0.5 + f);
            [a * a / 2.0, 0.75 - f * f, b * b / 2.0]
        };
        let (cx, cy) = (x.round(), y.round());
        let (across, down) = (weights(x - cx), weights(y - cy));
        let mut all = start;
        for (j, v) in down.iter().enumerate() {
            for (i, u) in across.iter().enumerate() {
                let cell = self.cell(cx as i32 + i as i32 - 1, cy as i32 + j as i32 - 1);
                add(&mut all, &cell.mix, u * v);
            }
        }
        all
    }

    fn at(&self, x: f32, y: f32) -> Mix {
        self.sum((x, y), 1.0, Mix::default(), |all, m, w| {
            all.water += m.water * w;
            all.road += m.road * w;
            all.rock += m.rock * w;
            for (to, from) in all.colors.iter_mut().zip(&m.colors) {
                for (to, from) in to.iter_mut().zip(from) {
                    *to += from * w;
                }
            }
        })
    }

    fn one(&self, x: f32, y: f32, of: impl Fn(&Mix) -> f32) -> f32 {
        self.sum((x, y), 1.0, 0.0, |all, m, w| *all += of(m) * w)
    }

    /// The colour of a point of the ground, as if it were flat. `hill` tells how
    /// it lies. The second number is how much the ground covers what is under
    /// it: water lets the reflections through.
    fn paint(&self, left: f32, top: f32, hill: Hill) -> (Color, f32) {
        let (x, y) = cell_at(left, top);
        // Edges wander away from the cells.
        let stray = |salt| {
            (value(x * 0.8, y * 0.8, salt) - 0.5) * 0.75
                + (value(x * 2.6, y * 2.6, salt + 1) - 0.5) * 0.22
        };
        let (wx, wy) = (x + stray(1), y + stray(3));
        let mix = self.at(wx, wy);
        let [grass, road, water, deck, rock] = mix.colors;
        // A point `up` units higher on the screen.
        let above = |up: f32, of: fn(&Mix) -> f32| self.one(wx - up / 32.0, wy - up / 32.0, of);

        // Rolling ground, lit from the upper left, with strokes of grass.
        let swell = |x: f32, y: f32| value(x * 0.5, y * 0.5, 7) + value(x * 1.3, y * 1.3, 8) * 0.4;
        let slope = swell(x - 0.25, y) - swell(x + 0.25, y);
        let tuft = value(x * 1.7, y * 1.7, 9);
        let sway = value(left * 0.03, top * 0.03, 10) * 9.0;
        let blade = value(left * 0.5 + (top + sway) * 0.09, (top + sway) * 0.2, 11) - 0.5;
        // Single blades stand out where the grass is thick.
        let spike = value(left * 0.62 - top * 0.05, top * 0.21, 23);
        let spike = step(0.74, 0.90, spike) - step(0.24, 0.10, spike) * 0.8;
        let lum = 1.0
            + slope * 0.20
            + (tuft - 0.5) * 0.16
            + blade * (0.05 + tuft * 0.14)
            + spike * step(0.35, 0.8, tuft) * 0.17;
        let wide = value(x * 0.21, y * 0.21, 12);
        let tone = blend(grass, [178.0, 160.0, 96.0], (wide - 0.45) * 0.42);
        let tone = blend(tone, [24.0, 34.0, 52.0], (0.5 - wide) * 0.5);
        let mut out = bright(tone, lum);
        if mix.rock > 0.05 {
            let grit = value(left * 0.16, top * 0.3, 13);
            let stony = bright(rock, 0.8 + grit * 0.35 + slope * 0.4);
            out = blend(
                out,
                stony,
                step(0.25, 0.8, mix.rock + (grit - 0.5) * 0.4) * 0.6,
            );
        }

        // Earth and stone show where a hill falls towards the viewer.
        let steep = hill.fall + (tuft - 0.5) * 9.0 + blade * 7.0;
        let crag = step(13.0, 16.5, steep);
        if crag > 0.0 {
            // Layers that lie one above the other, broken by upright cracks.
            let bend = value(left * 0.022, hill.high * 0.05, 24) * 26.0;
            let layer = value(left * 0.03, (hill.high + bend) * 0.20, 25);
            let block = value(left * 0.075, (hill.high + bend) * 0.11, 26);
            let crack = value(left * 0.21, hill.high * 0.045, 27);
            let grit = value(left * 0.55, hill.high * 0.6, 28);
            let mut stone = blend(rock, road, 0.30 + layer * 0.4);
            stone = bright(stone, 0.70 + block * 0.62 + (grit - 0.5) * 0.22);
            let gap = step(0.30, 0.20, layer) * 0.45 + step(0.27, 0.17, crack) * 0.55;
            stone = blend(stone, [20.0, 16.0, 30.0], gap.min(0.7));
            stone = blend(stone, bright(stone, 1.35), step(0.66, 0.80, layer) * 0.6);
            // Moss and grass hold on in places.
            stone = blend(stone, out, step(0.60, 0.78, tuft) * 0.7);
            out = blend(out, stone, crag);
        }
        // The turf hangs over its edge.
        let lip = step(9.0, 12.5, steep) * step(16.0, 13.0, steep);
        out = blend(out, bright(grass, 1.18), lip * 0.30);

        // Roads are worn in the middle, and grass hangs over their sides.
        let edge = mix.road + blade * 0.10 + (tuft - 0.5) * 0.06;
        if edge > 0.36 {
            let dirt = value(left * 0.11, top * 0.21, 14);
            let grit = value(left * 0.17, top * 0.31, 15);
            let worn = step(0.5, 0.85, mix.road);
            let mut way = bright(
                road,
                0.86 + worn * 0.13 + (dirt - 0.5) * 0.16 + slope * 0.12,
            );
            // Flat stones here and there.
            let stone = step(0.70, 0.78, grit) * step(0.4, 0.7, dirt);
            way = blend(way, bright(road, 1.14), stone * 0.4);
            way = blend(way, bright(road, 0.72), step(0.30, 0.16, grit) * 0.16);
            let dip = step(0.52, 0.42, above(3.0, |m| m.road));
            way = blend(way, [22.0, 20.0, 34.0], dip * 0.30);
            out = blend(out, bright(out, 0.72), step(0.36, 0.49, edge) * 0.6);
            out = blend(out, way, step(0.47, 0.53, edge));
        }

        let mut clear = 0.0;
        // Water lies lower, so that its far bank shows its earth.
        let deep = mix.water + blade * 0.02;
        if deep > 0.40 {
            const BANK: f32 = 6.0;
            let ripple = value(left * 0.045 + sway * 0.08, top * 0.32, 16);
            let ripple = ripple * 0.7 + value(left * 0.12, top * 0.7, 17) * 0.3;
            let far = step(0.5, 0.95, mix.water);
            let shallow = blend(water, [150.0, 190.0, 178.0], 0.30);
            let mut pool = blend(shallow, bright(water, 0.80), far);
            pool = blend(pool, [214.0, 236.0, 240.0], step(0.62, 0.74, ripple) * 0.17);
            pool = blend(pool, [14.0, 22.0, 46.0], step(0.40, 0.28, ripple) * 0.20);
            let foam = value(left * 0.09, top * 0.18, 18) * 0.05;
            let line = step(0.51, 0.54, deep) * step(0.60 + foam, 0.55 + foam, deep);
            pool = blend(pool, [222.0, 238.0, 236.0], line * 0.30);
            let back = above(BANK, |m| m.water);
            if back < 0.52 {
                let part = ((deep - 0.5) / (deep - back).max(0.02)).clamp(0.0, 1.0);
                let grain = value(left * 0.3, top * 0.08, 19);
                let earth = blend(road, [44.0, 34.0, 44.0], 0.42 + part * 0.34);
                let earth = bright(earth, 0.82 + grain * 0.3);
                let bank = step(0.52, 0.48, back);
                pool = blend(pool, earth, bank);
                clear = 1.0 - bank;
            } else {
                let wash = step(0.60, 0.52, back);
                pool = blend(pool, [226.0, 240.0, 238.0], wash * 0.32);
                clear = 1.0;
            }
            out = blend(out, bright(out, 0.78), step(0.40, 0.49, deep) * 0.5);
            clear *= step(0.485, 0.515, deep) * (1.0 - ripple * 0.35) * CLEAR;
            out = blend(out, pool, step(0.485, 0.515, deep));
        }

        // Decks and bridges are the work of people, so their sides are straight.
        let near = self.cell(x.round() as i32, y.round() as i32);
        let along = if near.planks_x { y } else { x };
        let plank = (along * 5.5).floor();
        let own = value(plank * 7.3, 3.0, 20) - 0.5;
        let on = |up: f32| {
            let at = (x - up / 32.0, y - up / 32.0);
            let deck = self.sum(at, 1.5, 0.0, |all, m, w| *all += m.deck * w);
            deck + own * 0.10 - 0.5
        };
        let here = on(0.0);
        if here > -0.5 || on(13.0) > -0.02 {
            out = blend(out, [10.0, 10.0, 26.0], step(-0.02, 0.16, on(13.0)) * 0.5);
            if on(5.0) > 0.0 {
                let side = bright(deck, 0.46 + own * 0.16);
                out = blend(out, side, step(-0.015, 0.015, on(5.0)));
                clear *= 1.0 - step(-0.015, 0.015, on(5.0));
            }
            let gap = ((along * 5.5).fract() - 0.5).abs();
            let grain = value(
                if near.planks_x { x * 3.0 } else { y * 3.0 } + plank * 9.0,
                along * 26.0,
                21,
            );
            let mut wood = bright(deck, 0.98 + own * 0.2 + (grain - 0.5) * 0.16);
            wood = blend(wood, [26.0, 20.0, 30.0], step(0.43, 0.49, gap) * 0.55);
            wood = blend(wood, bright(deck, 1.3), step(0.10, 0.03, here) * 0.35);
            out = blend(out, wood, step(-0.015, 0.015, here));
            clear *= 1.0 - step(-0.015, 0.015, here);
        }
        // Water lies even, whatever its banks do.
        let light = 1.0 + hill.turned * (1.0 - crag * 0.6) * (1.0 - step(0.45, 0.6, mix.water));
        let shade = (1.0 - hill.sun) * 0.34;
        let out = blend(bright(out, light), [14.0, 14.0, 40.0], shade);
        (out, 1.0 - clear)
    }
}

/// Paint one piece, blue first as gpui wants.
fn piece((px, py): (i32, i32), clearing: Option<Clearing>) -> RgbaImage {
    let (left, top) = (px * SIZE - LAP, py * SIZE - LAP);
    let side = SIZE + LAP * 2;
    // High ground shows above its place, so the piece reaches further down.
    let deep = side + relief::most() as i32 + 8;
    let heights = Heights::new((left - 16, top - 16), (side + 32, deep + 32), clearing);
    // The cells that lie in it, and some more for the stray edges.
    let corner = |x: i32, y: i32| cell_at((left + x) as f32, (top + y) as f32);
    let from = (corner(0, 0).0 as i32 - 4, corner(side, 0).1 as i32 - 4);
    let to = (
        corner(side, deep).0 as i32 + 4,
        corner(0, deep).1 as i32 + 4,
    );
    let patch = Patch::new(from, to, clearing);
    let pixels = (side * FINE) as u32;
    let mut out = RgbaImage::new(pixels, pixels);
    for x in 0..pixels {
        let left = left as f32 + (x as f32 + 0.5) / FINE as f32;
        // Down a column the ground comes nearer and nearer.
        let mut ground = heights.first(left, top as f32);
        for y in 0..pixels {
            let shown = top as f32 + (y as f32 + 0.5) / FINE as f32;
            ground = heights.ground(left, shown, ground);
            let hill = heights.hill(left, ground);
            let (color, cover) = patch.paint(left, ground, hill);
            let color = crate::diorama::by_day(color, 0xffe4bc);
            let [r, g, b] = color.map(|v| v.clamp(0.0, 255.0) as u8);
            out.put_pixel(x, y, Rgba([b, g, r, (cover * 255.0) as u8]));
        }
    }
    out
}

type Key = ((i32, i32), Option<Clearing>);

type Done = (Key, RgbaImage);

struct Store {
    /// `None` while it is painted. The number is when it was last wanted.
    pieces: HashMap<Key, (Option<Arc<RenderImage>>, u64)>,
    now: u64,
    done: (Sender<Done>, Receiver<Done>),
}

/// Paint everything again, because the light has changed.
pub fn forget() {
    STORE.with_borrow_mut(|store| {
        store.pieces.clear();
        // What is being painted now comes too late.
        store.done = channel();
    });
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store {
        pieces: HashMap::new(),
        now: 0,
        done: channel(),
    });
}

/// Paint `sky` under the pieces that are ready, for the water to show.
pub fn show_sky(
    bounds: Bounds<Pixels>,
    origin: (f32, f32),
    scale: f32,
    clearing: Option<Clearing>,
    sky: u32,
    window: &mut Window,
) {
    let side = SIZE as f32 * scale;
    let corner = |(x, y): (i32, i32)| {
        (
            origin.0 + (x * SIZE) as f32 * scale,
            origin.1 + (y * SIZE) as f32 * scale,
        )
    };
    STORE.with_borrow(|store| {
        for ((at, of), (image, _)) in &store.pieces {
            let (x, y) = corner(*at);
            let place = Bounds::new(point(px(x), px(y)), size(px(side), px(side)));
            if image.is_some() && *of == clearing && place.intersects(&bounds) {
                window.paint_quad(gpui::fill(place.dilate(px(0.5)), gpui::rgb(sky)));
            }
        }
    });
}

/// Paint the ground in `bounds`. The map's origin lies at `origin`, and `scale`
/// pixels are one map unit. A piece that is not ready yet shows at a later frame.
pub fn show(
    bounds: Bounds<Pixels>,
    origin: (f32, f32),
    scale: f32,
    clearing: Option<Clearing>,
    window: &mut Window,
    cx: &mut App,
) {
    let part = |v: Pixels, from: f32| ((f32::from(v) - from) / scale / SIZE as f32).floor() as i32;
    let (left, right) = (
        part(bounds.left(), origin.0),
        part(bounds.right(), origin.0),
    );
    let (top, bottom) = (
        part(bounds.top(), origin.1),
        part(bounds.bottom(), origin.1),
    );
    let seen = |x: i32, y: i32| (left..=right).contains(&x) && (top..=bottom).contains(&y);
    // What is in the window first, and then what is next to it.
    let mut wanted: Vec<_> = (top - 1..=bottom + 1)
        .flat_map(|y| (left - 1..=right + 1).map(move |x| (x, y)))
        .collect();
    wanted.sort_by_key(|(x, y)| !seen(*x, *y));
    STORE.with_borrow_mut(|store| {
        store.now += 1;
        while let Ok((key, image)) = store.done.1.try_recv() {
            if let Some((slot, _)) = store.pieces.get_mut(&key) {
                let frame = image::Frame::new(image);
                *slot = Some(Arc::new(RenderImage::new(vec![frame])));
            }
        }
        for (x, y) in wanted {
            let key = ((x, y), clearing);
            let (image, used) = store.pieces.entry(key).or_insert_with(|| {
                let done = store.done.0.clone();
                cx.background_executor()
                    .spawn(async move {
                        // Nobody waits for it when the client closes.
                        let _ = done.send((key, piece(key.0, key.1)));
                    })
                    .detach();
                (None, 0)
            });
            *used = store.now;
            let Some(image) = image.clone().filter(|_| seen(x, y)) else {
                continue;
            };
            let at = |v: i32, from: f32| px(from + (v * SIZE - LAP) as f32 * scale);
            let side = px((SIZE + LAP * 2) as f32 * scale);
            let place = Bounds::new(point(at(x, origin.0), at(y, origin.1)), size(side, side));
            // On whole pixels of the display, so that pieces meet exactly.
            let edge = |x: i32, y: i32| {
                let fine = window.scale_factor();
                let at = |v: i32, from: f32| {
                    px(((from + (v * SIZE) as f32 * scale) * fine).round() / fine)
                };
                point(at(x, origin.0), at(y, origin.1))
            };
            // Its outermost pixels would mix with what is beside it in memory, and
            // two layers of water would show as a line.
            let mask = gpui::ContentMask {
                bounds: Bounds::from_corners(edge(x, y), edge(x + 1, y + 1)),
            };
            window.with_content_mask(Some(mask), |window| {
                let _ = window.paint_image(place, place, Default::default(), image, 0, false);
            });
        }
        while store.pieces.len() > KEPT {
            let oldest = store.pieces.iter().min_by_key(|(_, (_, used))| *used);
            let Some((key, _)) = oldest.filter(|(_, (_, used))| *used < store.now) else {
                break;
            };
            let key = *key;
            if let Some((Some(image), _)) = store.pieces.remove(&key) {
                cx.drop_image(image, Some(window));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_join_without_a_seam() {
        // Around the cliffs at the shrine, one above the other.
        for (x, y) in (4..8).flat_map(|x| (10..14).map(move |y| (x, y))) {
            let (a, b) = (piece((x, y), None), piece((x, y + 1), None));
            let lap = (LAP * 2 * FINE) as u32;
            for x in (0..a.width()).step_by(7) {
                for y in 0..lap {
                    let above = a.get_pixel(x, a.height() - lap + y);
                    let below = b.get_pixel(x, y);
                    let off = (0..4).map(|i| above.0[i].abs_diff(below.0[i])).max();
                    assert!(off < Some(12), "{off:?} at {x} {y}: {above:?} {below:?}");
                }
            }
        }
        let (a, b) = (piece((3, 9), None), piece((4, 9), None));
        let lap = (LAP * 2 * FINE) as u32;
        for y in (0..a.height()).step_by(7) {
            for x in 0..lap {
                let left = a.get_pixel(a.width() - lap + x, y);
                let right = b.get_pixel(x, y);
                let off = (0..3).map(|i| left.0[i].abs_diff(right.0[i])).max();
                assert!(off < Some(9), "{off:?} at {x} {y}");
            }
        }
    }
}
