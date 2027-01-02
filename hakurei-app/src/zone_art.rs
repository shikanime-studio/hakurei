//! Paints the part of the land around the player: the ground, what stands on it,
//! and the people walking there. The land is drawn from flat shapes, so a new
//! zone needs no image files. The people are the figures in `art`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, IntoElement, Pixels, RenderImage, SharedString, Styled, TextRun,
    Window, point, px, rgb,
};
use hakurei_content::{Place, PlaceKind, SHRINE_CELL, SIDES, Side, Terrain, land, zones};
use hakurei_core::world::grid::Coord;

use crate::board::Board;
use crate::buildings;
use crate::diorama::{self, Extent, Finish};
use crate::ground::{self, Clearing, Cover, Soil};
use crate::people::{self, Facing, Pose, TRAVELLERS};
use crate::plants;
use crate::relief::{self, Arena};
use crate::scenery::{self, Kind, Tint, mix};
use crate::{art, theme};

/// Size of one cell on the map before scaling (2:1, isometric-view.md).
const HALF_W: f32 = 32.0;
const HALF_H: f32 = 16.0;
/// How tall somebody stands on it.
const FIGURE_HEIGHT: f32 = 50.0;
/// Where the flame of a lantern hangs over the ground.
const FLAME: f32 = 37.0;

/// The size of a person's picture, and how much of it lies below their feet.
fn person() -> (Extent, f32) {
    let size = Extent::from((people::WIDE as f32, people::HIGH as f32));
    let below = people::BELOW as f32 * people::SCALE + 2.0;
    (size.scaled(people::SCALE), below)
}

/// The colours of a zone.
#[derive(Clone, Copy)]
struct Palette {
    grass: [u32; 2],
    path: u32,
    floor: u32,
    flowers: u32,
    water: [u32; 2],
    leaves: [u32; 2],
    trunk: u32,
    rock: [u32; 3],
    wall: [u32; 2],
    roof: u32,
}

impl Palette {
    fn average(all: &[Self]) -> Self {
        let blend = |of: &dyn Fn(&Self) -> u32| {
            let channel = |shift: u32| {
                let sum: u32 = all.iter().map(|p| (of(p) >> shift) & 0xff).sum();
                (sum / all.len() as u32) << shift
            };
            channel(16) | channel(8) | channel(0)
        };
        Self {
            grass: [blend(&|p| p.grass[0]), blend(&|p| p.grass[1])],
            path: blend(&|p| p.path),
            water: [blend(&|p| p.water[0]), blend(&|p| p.water[1])],
            // Nothing else reaches from one region into another.
            ..all[0]
        }
    }

    /// The colours of what grows here.
    fn tint(&self) -> Tint {
        Tint {
            leaves: self.leaves,
            trunk: self.trunk,
            rock: self.rock,
            flowers: self.flowers,
            grass: self.grass[0],
        }
    }

    /// The land as it is now. What `diorama::by_day` does comes on top of this.
    fn in_this_light(self) -> Self {
        if theme::is_dark() {
            return self.at_dusk();
        }
        Self {
            grass: self.grass.map(|c| mix(c, 0x9ab86a, 14)),
            leaves: self.leaves.map(|c| mix(c, 0x6f9a4a, 10)),
            ..self
        }
    }

    /// The land at dusk, so that the people and the exits stand out from it.
    fn at_dusk(self) -> Self {
        let dim = |color: u32| mix(muted(color), 0x2c2a4c, 22);
        Self {
            grass: self.grass.map(dim),
            path: dim(self.path),
            floor: mix(dim(self.floor), 0x3a2c30, 30),
            flowers: mix(muted(self.flowers), 0x2c2a4c, 8),
            water: self.water.map(dim),
            leaves: self.leaves.map(|c| mix(dim(c), 0x7a6a48, 12)),
            trunk: dim(self.trunk),
            rock: self.rock.map(dim),
            wall: self.wall.map(dim),
            roof: dim(self.roof),
        }
    }
}

/// A colour with less of its strength, as things have it outdoors.
pub fn muted(color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes().map(u32::from);
    let grey = (r * 3 + g * 5 + b * 2) / 10;
    mix(color, grey << 16 | grey << 8 | grey, 24)
}

fn palette(zone: &str) -> Palette {
    let base = Palette {
        grass: [0x4f7a46, 0x547f4a],
        path: 0xb59f78,
        floor: 0xa98f6d,
        flowers: 0xf0d264,
        water: [0x2f6690, 0x5b93b8],
        leaves: [0x2c5a35, 0x3f7a45],
        trunk: 0x5a4030,
        rock: [0x6d6a70, 0x504d55, 0x86838a],
        wall: [0xd9cdb4, 0xb8aa8e],
        roof: 0x5d6470,
    };
    match zone {
        "hakurei_shrine" => Palette {
            flowers: 0xf2b8c6,
            wall: [0xe6dcc8, 0xc6b89f],
            roof: 0xb5342e,
            ..base
        },
        "forest_of_magic" => Palette {
            grass: [0x35513f, 0x395743],
            path: 0x7d7360,
            leaves: [0x1f3f35, 0x2f5a48],
            ..base
        },
        "misty_lake" => Palette {
            grass: [0x5c8272, 0x628879],
            water: [0x4a86b0, 0x9cc7dd],
            leaves: [0x33604f, 0x4b8069],
            ..base
        },
        "scarlet_devil_mansion" => Palette {
            path: 0x9d8478,
            floor: 0x7a2630,
            flowers: 0xd8344a,
            wall: [0x9c2f35, 0x74212a],
            roof: 0x4c1820,
            ..base
        },
        "youkai_mountain" => Palette {
            grass: [0x7a7a45, 0x80804a],
            leaves: [0xa14a24, 0xc9762f],
            wall: [0xe6dcc8, 0xc6b89f],
            roof: 0x3f6b57,
            ..base
        },
        "bamboo_forest" => Palette {
            grass: [0x2f4a3f, 0x334f43],
            path: 0x77765f,
            leaves: [0x4b8a4f, 0x74b362],
            ..base
        },
        "netherworld" => Palette {
            grass: [0x59607a, 0x5e6580],
            path: 0x9a98a8,
            floor: 0xb4b2c0,
            flowers: 0xf3c9dc,
            leaves: [0xc77f9f, 0xeeb2cb],
            rock: [0x4b4f68, 0x383b52, 0x62667f],
            ..base
        },
        "former_hell" => Palette {
            grass: [0x4a3532, 0x503a36],
            path: 0x80604e,
            floor: 0x8a5a3c,
            water: [0xb8431c, 0xf0912e],
            rock: [0x3e2f33, 0x2b2024, 0x544046],
            wall: [0x8c4a34, 0x693525],
            roof: 0x2e2a35,
            ..base
        },
        "muenzuka" => Palette {
            grass: [0x6b6350, 0x716955],
            path: 0x948669,
            floor: 0x6e5a48,
            flowers: 0xe0322f,
            water: [0x3c4a5e, 0x64748a],
            leaves: [0x4a4a3a, 0x5f5c46],
            ..base
        },
        _ => base,
    }
}

/// How somebody looks from afar.
#[derive(Clone, Copy)]
pub struct Look(&'static str);

impl Look {
    /// The character the player chose.
    pub fn of_class(class: u32) -> Self {
        Self(art::class_name(class).unwrap_or("reimu"))
    }

    /// Another player, who always looks the same.
    pub fn of_player(number: u64) -> Self {
        Self(TRAVELLERS[number as usize % TRAVELLERS.len()])
    }

    fn of_place(place: &Place) -> Self {
        Self(match place.id {
            "shrine_reimu" => "reimu",
            "forest_marisa" => "marisa",
            "forest_alice" => "alice",
            "village_school" => "keine",
            "village_archive" => "akyuu",
            "mansion_hall" | "bamboo_thicket" => "remilia",
            "mansion_library" => "patchouli",
            "mountain_moriya" => "sanae",
            "mountain_aya" => "aya",
            "mountain_nitori" => "nitori",
            "mountain_patrol" => "momiji",
            "bamboo_guide" => "mokou",
            "hell_yuugi" => "yuugi",
            "hell_parsee" => "parsee",
            "hell_satori" => "satori",
            "muenzuka_ferry" => "komachi",
            "lake_ice" => "cirno",
            _ => hakurei_content::catalog()
                .figure_at(place)
                .unwrap_or("fairy"),
        })
    }
}

/// Somebody on the map, at a position between cells while they walk.
pub struct Figure {
    pub at: (f32, f32),
    pub pose: Pose,
    pub look: Look,
    pub name: Option<SharedString>,
    /// The player themselves gets a ring on the ground.
    pub own: bool,
}

/// Where the land lies on the screen.
#[derive(Clone, Copy)]
pub struct View {
    origin: (f32, f32),
    scale: f32,
    /// Where the ground is even for a duel.
    arena: Option<Arena>,
}

impl View {
    /// Look at `camera`, a position in the land, from the middle of `bounds`.
    pub fn around(camera: (f32, f32), bounds: Bounds<Pixels>) -> Self {
        Self::near(camera, bounds, 1.5, (0.5, 0.5))
    }

    /// Look at `camera` from `zoom` times as near. It lies at `spot`, a part of
    /// the width and the height of `bounds`.
    fn near(camera: (f32, f32), bounds: Bounds<Pixels>, zoom: f32, spot: (f32, f32)) -> Self {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        // A larger window shows the land larger, and only a little more of it.
        let scale = (height / 720.0).max(width / 1280.0).clamp(0.6, 3.0) * zoom;
        let (x, y) = center(camera);
        let y = y - relief::height(camera, None);
        Self {
            origin: (
                f32::from(bounds.origin.x) + width * spot.0 - x * scale,
                f32::from(bounds.origin.y) + height * spot.1 - y * scale,
            ),
            scale,
            arena: None,
        }
    }

    /// Where a point of the flat map shows, in map units: hills raise it.
    fn lay(&self, (left, top): (f32, f32)) -> (f32, f32) {
        let high = relief::height(ground::cell_at(left, top), self.arena);
        (left, top - high)
    }

    /// Where the ground of a position in the land shows, in map units.
    fn stand(&self, at: (f32, f32)) -> (f32, f32) {
        self.lay(center(at))
    }

    /// The same for the middle of a cell.
    fn middle(&self, cell: Coord) -> (f32, f32) {
        self.stand((cell.x as f32, cell.y as f32))
    }

    /// The cells to paint for `bounds`, from the back to the front.
    fn cells(&self, bounds: Bounds<Pixels>) -> impl Iterator<Item = Coord> + use<> {
        // The cherry tree rises this far above its cell.
        const TALLEST: f32 = 250.0;
        let across = |x: Pixels| (f32::from(x) - self.origin.0) / self.scale / HALF_W;
        let down = |y: Pixels, more| ((f32::from(y) - self.origin.1) / self.scale + more) / HALF_H;
        let (left, right) = (across(bounds.left()), across(bounds.right()));
        let (top, bottom) = (
            down(bounds.top(), 0.0),
            down(bounds.bottom(), TALLEST + relief::most()),
        );
        let lowest = (f32::from(bounds.bottom()) - self.origin.1) / self.scale + TALLEST;
        let view = *self;
        let (left, right) = (left.floor() as i32 - 1, right.ceil() as i32 + 1);
        (top.floor() as i32 - 1..=bottom.ceil() as i32 + 1).flat_map(move |sum| {
            (left..=right)
                .filter(move |across| (sum + across) % 2 == 0)
                .map(move |across| Coord::new((sum + across) / 2, (sum - across) / 2))
                .filter(move |cell| view.middle(*cell).1 < lowest)
        })
    }

    /// The cell that a player means with a point of the window: the one of the
    /// place drawn there, which may rise above other cells, or the ground.
    pub fn pick(&self, at: gpui::Point<Pixels>) -> Coord {
        places()
            .map(|(cell, _)| cell)
            .filter(|cell| self.covers((cell.x as f32, cell.y as f32), at))
            // The one in front.
            .max_by_key(|cell| cell.x + cell.y)
            .unwrap_or_else(|| self.cell(at))
    }

    /// Whether somebody who stands at `figure` is drawn under a point of the
    /// window.
    pub fn covers(&self, figure: (f32, f32), at: gpui::Point<Pixels>) -> bool {
        let x = (f32::from(at.x) - self.origin.0) / self.scale;
        let y = (f32::from(at.y) - self.origin.1) / self.scale;
        let (cx, cy) = self.stand(figure);
        (x - cx).abs() < 14.0 && (-FIGURE_HEIGHT..6.0).contains(&(y - cy))
    }

    /// The cell under a point of the window.
    fn cell(&self, at: gpui::Point<Pixels>) -> Coord {
        let left = (f32::from(at.x) - self.origin.0) / self.scale;
        let shown = (f32::from(at.y) - self.origin.1) / self.scale;
        // Go down from the spot until the ground there is raised up to it.
        let mut top = shown;
        for _ in 0..24 {
            top += shown - self.lay((left, top)).1;
        }
        let (x, y) = ground::cell_at(left, top);
        Coord::new(x.round() as i32, y.round() as i32)
    }
}

/// Every place and its cell in the land.
pub fn places() -> impl Iterator<Item = (Coord, &'static Place)> {
    zones()
        .iter()
        .flat_map(|zone| zone.places.iter().map(|p| (zone.cell(p.pos), p)))
}

/// The colour of a cell on the map of Gensokyo.
pub fn map_color(cell: Coord) -> u32 {
    let colors = palette(land().zone(cell).id).in_this_light();
    match land().terrain(cell) {
        Terrain::Path | Terrain::Floor | Terrain::Place => colors.path,
        Terrain::Tree | Terrain::Bamboo => colors.leaves[0],
        Terrain::Rock => colors.rock[1],
        Terrain::Water => colors.water[0],
        Terrain::Wall => colors.roof,
        Terrain::Grass | Terrain::Flowers => colors.grass[0],
    }
}

/// All that is known about how a cell looks. It never changes, so it is worked
/// out once.
#[derive(Clone, Copy)]
struct Tile {
    terrain: Terrain,
    /// The region whose plants grow here.
    region: &'static str,
    /// Colours of the ground, blended with those of regions close by.
    colors: Palette,
    /// Colours of what grows here, which are the region's own.
    tint: Tint,
    grows: Option<Kind>,
    /// The first and the last cell of the hall this wall is part of.
    hall: Option<(Coord, Coord)>,
    /// A number that is always the same for a cell and tells it from others.
    dice: u32,
}

thread_local! {
    static LEADERS: RefCell<Vec<(&'static str, &'static Side)>> = RefCell::default();
}

/// Who leads which region. Its banners stand at every lantern and place there.
pub fn set_leaders(leaders: Vec<(&'static str, &'static Side)>) {
    LEADERS.set(leaders);
}

pub fn leader(region: &str) -> Option<&'static Side> {
    LEADERS.with_borrow(|all| Some(all.iter().find(|(zone, _)| *zone == region)?.1))
}

/// Work the land out again, because the light has changed.
pub fn forget() {
    TILES.with_borrow_mut(HashMap::clear);
}

thread_local! {
    static TILES: RefCell<HashMap<(i32, i32), Tile>> = RefCell::default();
}

fn tile(cell: Coord) -> Tile {
    TILES.with_borrow_mut(|tiles| {
        *tiles
            .entry((cell.x, cell.y))
            .or_insert_with(|| Tile::new(cell))
    })
}

/// How far the light of a lantern reaches, in cells.
const LIGHT: i32 = 4;

/// The lantern nearest to a cell, if its light reaches there.
fn lantern(cell: Coord) -> Option<Coord> {
    thread_local! {
        static NEAR: RefCell<HashMap<(i32, i32), Option<Coord>>> = RefCell::default();
    }
    NEAR.with_borrow_mut(|near| {
        *near.entry((cell.x, cell.y)).or_insert_with(|| {
            let far = |c: &Coord| (c.x - cell.x).pow(2) + (c.y - cell.y).pow(2);
            (-LIGHT..=LIGHT)
                .flat_map(|y| (-LIGHT..=LIGHT).map(move |x| (x, y)))
                .map(|(x, y)| Coord::new(cell.x + x, cell.y + y))
                .filter(|c| *c != cell && tile(*c).grows == Some(Kind::Lantern))
                .min_by_key(far)
        })
    })
}

/// Whether there is water below a cell on the screen, near enough to show what
/// stands there.
fn by_water(cell: Coord) -> bool {
    let water = |x, y| land().terrain(Coord::new(cell.x + x, cell.y + y)) == Terrain::Water;
    (0..4).any(|i| water(i, i) || water(i + 1, i) || water(i, i + 1))
}

fn dice(cell: Coord) -> u32 {
    let mixed =
        (cell.x as u32).wrapping_mul(0x9e37_79b1) ^ (cell.y as u32).wrapping_mul(0x85eb_ca6b);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed ^ (mixed >> 13)
}

/// A number from 0 to 1 that changes slowly over the land, within about `wide`
/// cells.
fn rolling(cell: Coord, wide: f32, salt: u32) -> f32 {
    let (x, y) = (cell.x as f32 / wide, cell.y as f32 / wide);
    let at = |dx: i32, dy: i32| {
        let near = Coord::new(x.floor() as i32 + dx, y.floor() as i32 + dy);
        crate::danmaku::noise(dice(near), salt)
    };
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - x.floor()), ease(y - y.floor()));
    let row = |dy| at(0, dy) * (1.0 - u) + at(1, dy) * u;
    row(0) * (1.0 - v) + row(1) * v
}

/// Whether a place of the land is close behind a cell on the screen.
fn before_place(cell: Coord) -> bool {
    (0..7)
        .flat_map(|x| (0..7).map(move |y| (x, y)))
        .any(|(x, y): (i32, i32)| {
            let near = (x - y).abs() <= 2 && x + y < 10;
            near && land().terrain(Coord::new(cell.x - x, cell.y - y)) == Terrain::Place
        })
}

/// How far a plant stands from the middle of its cell, so that no rows show.
fn strayed(kind: Kind, dice: u32) -> (f32, f32) {
    let most = match kind {
        Kind::Lantern | Kind::Mushroom => return (0.0, 0.0),
        Kind::Rock | Kind::Ember => 5.0,
        _ => 11.0,
    };
    let of = |shift: u32| ((dice >> shift) & 63) as f32 / 31.5 - 1.0;
    (of(4) * most, of(17) * most / 2.0)
}

impl Tile {
    fn new(cell: Coord) -> Self {
        let land = land();
        let dice = dice(cell);
        let beside = |x, y| Coord::new(cell.x + x, cell.y + y);
        let mut terrain = land.terrain(cell);
        // Somebody inside a building stands on its floor.
        if terrain == Terrain::Place && land.terrain(beside(0, 1)) == Terrain::Floor {
            terrain = Terrain::Floor;
        }

        // Near a border plants of both regions mix, and the ground changes
        // little by little.
        let (dx, dy) = ((dice >> 8) % 7, (dice >> 12) % 7);
        let region = land.zone(beside(dx as i32 - 3, dy as i32 - 3)).id;
        let own = palette(region).in_this_light();
        let around = [
            (0, 0),
            (6, 0),
            (-6, 0),
            (0, 6),
            (0, -6),
            (3, 3),
            (-3, -3),
            (3, -3),
            (-3, 3),
        ];
        let around = around.map(|(x, y)| palette(land.zone(beside(x, y)).id).in_this_light());
        let mut colors = Palette::average(&around);
        // Lush and dry patches, and a road that is worn here and there.
        let (patch, worn) = (rolling(cell, 6.0, 1), rolling(cell, 3.0, 2));
        let vary = |color: u32, t: f32, light: u32| match t > 0.5 {
            true => mix(color, light, ((t - 0.5) * 48.0) as u32),
            false => mix(color, 0x16202a, ((0.5 - t) * 60.0) as u32),
        };
        colors.grass = colors.grass.map(|c| vary(c, patch, 0xa08a50));
        colors.path = vary(colors.path, worn, 0xc8b490);

        let by_road = || {
            [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(x, y)| land.terrain(beside(*x, *y)) == Terrain::Path)
        };
        let grows = match terrain {
            // Only where nobody can walk, so that it is in nobody's way.
            Terrain::Tree | Terrain::Rock | Terrain::Bamboo
                if dice.is_multiple_of(6) && by_road() =>
            {
                Some(Kind::Lantern)
            }
            // A tree would hide whoever stands right behind it.
            Terrain::Tree | Terrain::Bamboo if before_place(cell) => Some(match dice % 3 {
                0 => Kind::Tuft,
                _ => Kind::Bush,
            }),
            Terrain::Tree => Some(tree(region, dice)),
            Terrain::Bamboo => Some(Kind::Bamboo),
            Terrain::Rock => Some(match region {
                "youkai_mountain" if dice % 5 < 2 => Kind::Round,
                "netherworld" if dice % 5 < 2 => Kind::Round,
                "former_hell" if dice.is_multiple_of(4) => Kind::Ember,
                "former_hell" if dice % 9 == 1 => Kind::Bare,
                _ => Kind::Rock,
            }),
            Terrain::Flowers => Some(Kind::Flowers),
            Terrain::Grass if dice.is_multiple_of(6) => Some(Kind::Tuft),
            _ => None,
        };
        Self {
            terrain,
            region,
            colors,
            // Bamboo is green wherever it grows.
            tint: match grows {
                Some(Kind::Bamboo) => palette("bamboo_forest").in_this_light().tint(),
                _ => own.tint(),
            },
            grows,
            hall: (terrain == Terrain::Wall).then(|| hall(cell)).flatten(),
            dice,
        }
    }
}

/// The ground of a cell.
pub fn soil(cell: Coord) -> Soil {
    let Tile {
        terrain, colors, ..
    } = tile(cell);
    let water = |x, y| land().terrain(Coord::new(x, y)) == Terrain::Water;
    let deck = |x, y| land().terrain(Coord::new(x, y)) == Terrain::Floor;
    // Water on both sides within a few planks.
    let over = |dx: i32, dy: i32| {
        [1, -1].into_iter().all(|to| {
            (1..5)
                .map(|i| (cell.x + dx * i * to, cell.y + dy * i * to))
                .find(|(x, y)| !deck(*x, *y))
                .is_some_and(|(x, y)| water(x, y))
        })
    };
    let cover = match terrain {
        Terrain::Path => Cover::Road,
        Terrain::Floor if over(0, 1) => Cover::BridgeX,
        Terrain::Floor if over(1, 0) => Cover::BridgeY,
        Terrain::Floor | Terrain::Wall => Cover::Deck,
        Terrain::Water => Cover::Water,
        Terrain::Rock => Cover::Rock,
        _ => Cover::Grass,
    };
    Soil {
        cover,
        grass: colors.grass[0],
        road: colors.path,
        water: colors.water[0],
        deck: colors.floor,
        rock: colors.rock[1],
    }
}

/// The first and the last cell of the building at `cell`, if it is a solid block
/// that one roof can cover.
pub fn hall(cell: Coord) -> Option<(Coord, Coord)> {
    let wall = |x: i32, y: i32| land().terrain(Coord::new(x, y)) == Terrain::Wall;
    let (mut a, mut b) = (cell, cell);
    while wall(a.x - 1, cell.y) {
        a.x -= 1;
    }
    while wall(b.x + 1, cell.y) {
        b.x += 1;
    }
    while wall(cell.x, a.y - 1) {
        a.y -= 1;
    }
    while wall(cell.x, b.y + 1) {
        b.y += 1;
    }
    let solid = (a.x..=b.x).all(|x| (a.y..=b.y).all(|y| wall(x, y)));
    let alone = (a.x..=b.x).all(|x| !wall(x, a.y - 1) && !wall(x, b.y + 1))
        && (a.y..=b.y).all(|y| !wall(a.x - 1, y) && !wall(b.x + 1, y));
    (solid && alone && (b.x > a.x || b.y > a.y)).then_some((a, b))
}

/// The kind of tree that stands in a region.
fn tree(region: &str, dice: u32) -> Kind {
    match region {
        "former_hell" | "muenzuka" => {}
        // Undergrowth between the trees.
        _ if (dice >> 5).is_multiple_of(7) => return Kind::Bush,
        _ => {}
    }
    match region {
        "forest_of_magic" => match dice % 9 {
            0 => Kind::Mushroom,
            1..=5 => Kind::Pine,
            _ => Kind::Round,
        },
        "misty_lake" if dice % 5 < 3 => Kind::Pine,
        "scarlet_devil_mansion" if dice % 5 < 2 => Kind::Pine,
        "hakurei_shrine" if dice.is_multiple_of(5) => Kind::Pine,
        "muenzuka" if dice % 5 < 3 => Kind::Bare,
        "former_hell" => Kind::Bare,
        _ => Kind::Round,
    }
}

struct Pen<'a> {
    view: View,
    bounds: Bounds<Pixels>,
    /// Whose light falls on everything.
    region: &'static str,
    window: &'a mut Window,
    cx: &'a mut App,
}

/// The middle of a cell in map units.
fn center((x, y): (f32, f32)) -> (f32, f32) {
    ((x - y) * HALF_W, (x + y) * HALF_H)
}

/// Whether something that stands at `at`, and reaches `wide` to both sides and
/// `high` up, hides one of the points `seen` behind it.
fn hides(at: (f32, f32), seen: &[(f32, f32)], wide: f32, high: f32) -> bool {
    seen.iter()
        .any(|(x, y)| (at.0 - x).abs() < wide && (1.0..high).contains(&(at.1 - y)))
}

impl Pen<'_> {
    /// Where a point of the map lies in the window.
    fn spot(&self, at: (f32, f32)) -> (f32, f32) {
        let View { origin, scale, .. } = self.view;
        (origin.0 + at.0 * scale, origin.1 + at.1 * scale)
    }

    fn blur(&self, at: (f32, f32)) -> u8 {
        diorama::blur_at(self.spot(at).1, self.bounds)
    }

    /// A picture of `size` map units with the middle of its lower edge at `foot`.
    fn sprite(
        &mut self,
        image: Option<Arc<RenderImage>>,
        foot: (f32, f32),
        size: impl Into<Extent>,
    ) {
        let size = size.into();
        let middle = self.spot((foot.0, foot.1 - size.high / 2.0));
        let scale = self.view.scale;
        let (wide, high) = size.whole();
        diorama::paint_at(self.window, image, middle, (wide * scale, high * scale));
    }

    /// What the water in front shows of a picture that stands at `at`.
    fn reflect(
        &mut self,
        image: Option<&Arc<RenderImage>>,
        at: (f32, f32),
        size: impl Into<Extent>,
        below: f32,
    ) {
        let size = size.into();
        // The water lies lower than its bank.
        const BANK: f32 = 5.0;
        let Some(image) = image.and_then(|i| diorama::mirrored(i, size, below)) else {
            return;
        };
        let (wide, high) = size.whole();
        let sway = (diorama::clock() * 1.3 + at.0 * 0.05).sin() * 0.9;
        let middle = self.spot((at.0 + sway, at.1 + BANK + high / 2.0));
        let scale = self.view.scale;
        diorama::paint_at(
            self.window,
            Some(image),
            middle,
            (wide * scale, high * scale),
        );
    }

    /// The light of the lantern nearest to `cell` on a picture that stands at
    /// `at`, whose lower edge has its middle at `foot`.
    fn lamplight(
        &mut self,
        image: Option<&Arc<RenderImage>>,
        cell: (f32, f32),
        foot: (f32, f32),
        size: impl Into<Extent>,
    ) {
        if !theme::is_dark() {
            return;
        }
        let size = size.into();
        let near = Coord::new(cell.0.round() as i32, cell.1.round() as i32);
        let Some((image, lamp)) = image.zip(lantern(near)) else {
            return;
        };
        if let Some(turn) = buildings::turn(image) {
            let light = self.shape_light(image, &turn, lamp, foot, (size.wide, size.high));
            self.sprite(light, foot, size);
            return;
        }
        let (x, y) = (lamp.x as f32 - cell.0, lamp.y as f32 - cell.1);
        let power = (1.0 - x.hypot(y) / (LIGHT as f32 + 0.6)).max(0.0).powf(0.8);
        let power = (power * diorama::Lamp::MOST as f32).round() as u32;
        if power == 0 {
            return;
        }
        let lamp = diorama::Lamp {
            right: x > y,
            front: x + y > -0.5,
            power,
        };
        let light = diorama::lit(image, lamp);
        self.sprite(light, foot, size);
    }

    /// The light of a lantern on a picture whose shape is known.
    fn shape_light(
        &self,
        image: &Arc<RenderImage>,
        turn: &image::RgbaImage,
        lamp: Coord,
        foot: (f32, f32),
        size: (f32, f32),
    ) -> Option<Arc<RenderImage>> {
        let at = self.view.middle(lamp);
        let from = (at.0 - foot.0, at.1 - FLAME - foot.1);
        // What stands lower on the screen stands nearer.
        let nearer = (at.1 - foot.1 + 16.0) * 1.7;
        diorama::lit_by_shape(
            image,
            turn,
            (size.0 / 2.0, size.1),
            (from.0, from.1, nearer),
        )
    }

    /// Mist over everything that is painted already, as wide as the window. The
    /// further away the row `sum` of cells is, the thicker it lies.
    fn mist(&mut self, sum: i32) {
        const EVERY: i32 = 4;
        if sum.rem_euclid(EVERY) != 0 {
            return;
        }
        let (left, right) = (
            f32::from(self.bounds.left()),
            f32::from(self.bounds.right()),
        );
        let (top, high) = (
            f32::from(self.bounds.top()),
            f32::from(self.bounds.size.height),
        );
        // The row's height is that of its middle in the window.
        let View { origin, scale, .. } = self.view;
        let across = ((left + right) / 2.0 - origin.0) / scale;
        let row = self.spot(self.view.lay((across, sum as f32 * HALF_H))).1;
        let far = 1.0 - (row - top) / (high * 0.52);
        let thick = ((far * 5.0).ceil() as i32).clamp(0, 5) as u32;
        if thick == 0 {
            return;
        }
        let mood = diorama::mood(self.region);
        let color = mix(mix(mood.sun, 0xc8d0e0, 45), mood.shade, 22);
        let image = diorama::wisps(color << 8 | (thick * 17), 0);
        // It drifts, and it is tied to the land and not to the window.
        let wide = 620.0 * scale;
        let drift = diorama::clock() * (4.0 + (sum.rem_euclid(3)) as f32 * 2.0) * scale;
        let start = origin.0 + drift + dice(Coord::new(sum, 5)) as f32 % 600.0 * scale;
        let step = wide * 0.62;
        let first = ((left - start) / step).floor() as i32 - 1;
        let last = ((right - start) / step).ceil() as i32 + 1;
        for i in first..=last {
            let at = (start + i as f32 * step, row - 26.0 * scale);
            diorama::paint_at(self.window, image.clone(), at, (wide, 120.0 * scale));
        }
    }

    /// The shadows of clouds that drift over the land.
    fn clouds(&mut self) {
        // No sky over the underworld.
        if self.region == "former_hell" {
            return;
        }
        const APART: (f32, f32) = (1500.0, 900.0);
        let View { origin, scale, .. } = self.view;
        let t = diorama::clock();
        let moved = (origin.0 + t * 15.0 * scale, origin.1 + t * 7.5 * scale);
        let part = |v: Pixels, from: f32, apart: f32| (f32::from(v) - from) / scale / apart;
        let x0 = part(self.bounds.left(), moved.0, APART.0).floor() as i32 - 1;
        let x1 = part(self.bounds.right(), moved.0, APART.0).ceil() as i32 + 1;
        let y0 = part(self.bounds.top(), moved.1, APART.1).floor() as i32 - 1;
        let y1 = part(self.bounds.bottom(), moved.1, APART.1).ceil() as i32 + 1;
        let image = diorama::wisps(0x0a0c_2468, 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let own = dice(Coord::new(x, y));
                let stray = |shift: u32| ((own >> shift) & 255) as f32 / 255.0;
                let at = (
                    moved.0 + (x as f32 + stray(0) * 0.6) * APART.0 * scale,
                    moved.1 + (y as f32 + stray(8) * 0.6) * APART.1 * scale,
                );
                let wide = (900.0 + stray(16) * 700.0) * scale;
                diorama::paint_at(self.window, image.clone(), at, (wide, wide * 0.5));
            }
        }
    }

    /// Leaves right in front of the camera. They pass faster than the land, and
    /// only along the upper and the lower edge, where they hide nothing.
    fn leaves(&mut self) {
        const FASTER: f32 = 1.7;
        const APART: f32 = 520.0;
        let sheet = match self.region {
            "bamboo_forest" => "bamboo",
            "former_hell" | "muenzuka" => "bare",
            _ => "broad",
        };
        let View { origin, scale, .. } = self.view;
        let (left, top) = (f32::from(self.bounds.left()), f32::from(self.bounds.top()));
        let (wide, high) = (
            f32::from(self.bounds.size.width),
            f32::from(self.bounds.size.height),
        );
        // Where the middle of the window is in the land.
        let camera = (
            (left + wide / 2.0 - origin.0) / scale,
            (top + high / 2.0 - origin.1) / scale,
        );
        let tint = palette(self.region).in_this_light().tint();
        for hang in [true, false] {
            let salt = if hang { 11 } else { 77 };
            let start = camera.0 * FASTER;
            let half = wide / scale / 2.0 + 300.0;
            let first = ((start - half) / APART).floor() as i32;
            let last = ((start + half) / APART).ceil() as i32;
            for i in first..=last {
                let own = dice(Coord::new(i, salt));
                let stray = (own & 255) as f32 / 255.0;
                let variant = (own >> 9) % plants::variants(sheet);
                let image = plants::picture(self.region, sheet, variant, tint, false, 2);
                let Some(image) = image.and_then(|i| diorama::close(&i, hang)) else {
                    continue;
                };
                // It comes into view and leaves again on the way up or down. Its
                // blur has some empty room.
                let phase = stray * 6.3 + camera.1 * 0.006;
                let into = 84.0 + 44.0 * phase.sin();
                let breeze = (diorama::clock() * 0.7 + stray * 9.0).sin() * 3.0;
                let size = (330.0 + stray * 130.0, 230.0 + stray * 70.0);
                let x = (i as f32 + stray * 0.5) * APART - start + breeze;
                let edge = size.1 * 0.5 - into;
                let at = (
                    left + wide / 2.0 + x * scale,
                    match hang {
                        true => top - edge * scale,
                        false => top + high + edge * scale,
                    },
                );
                diorama::paint_at(
                    self.window,
                    Some(image),
                    at,
                    (size.0 * scale, size.1 * scale),
                );
            }
        }
    }

    /// The shadow of a picture that stands on the ground at `at`, with `below`
    /// units of it under that point.
    fn cast(
        &mut self,
        image: Option<&Arc<RenderImage>>,
        at: (f32, f32),
        size: impl Into<Extent>,
        below: f32,
    ) {
        let size = size.into();
        self.shade(at, image.and_then(|i| diorama::cast(i, size, below)));
    }

    /// Paint a shadow whose owner stands at `at`.
    fn shade(&mut self, at: (f32, f32), shadow: Option<diorama::Cast>) {
        let Some((shadow, corner, (wide, high))) = shadow else {
            return;
        };
        let middle = (at.0 + corner.0 + wide / 2.0, at.1 + corner.1 + high / 2.0);
        let (middle, scale) = (self.spot(middle), self.view.scale);
        diorama::paint_at(
            self.window,
            Some(shadow),
            middle,
            (wide * scale, high * scale),
        );
    }

    /// A picture that stands on the ground, and its shadow.
    fn upright(
        &mut self,
        image: Option<Arc<RenderImage>>,
        at: (f32, f32),
        size: impl Into<Extent>,
        below: f32,
    ) {
        let size = size.into();
        self.cast(image.as_ref(), at, size, below);
        self.sprite(image, (at.0, at.1 + below), size);
    }

    /// Light or shadow around `at`, of a colour and its strength.
    fn glow(&mut self, at: (f32, f32), (wide, high): (f32, f32), color: u32) {
        let (middle, scale) = (self.spot(at), self.view.scale);
        let image = diorama::glow_of(color);
        diorama::paint_at(self.window, image, middle, (wide * scale, high * scale));
    }

    fn label(&mut self, at: (f32, f32), text: SharedString, color: u32) {
        let size = px((12.0 * self.view.scale).clamp(10.0, 18.0));
        let mut font = self.window.text_style().font();
        font.weight = gpui::FontWeight::MEDIUM;
        let run = TextRun {
            len: text.len(),
            font,
            color: rgb(color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = self
            .window
            .text_system()
            .shape_line(text, size, &[run], None);
        let View { origin, scale, .. } = self.view;
        let left = px(origin.0 + at.0 * scale) - line.width / 2.0;
        let top = px(origin.1 + at.1 * scale) - size;
        let plate = Bounds::new(
            point(left - px(5.0), top - px(2.0)),
            gpui::size(line.width + px(10.0), size * 1.4 + px(4.0)),
        );
        self.window.paint_quad(
            gpui::fill(plate, gpui::rgba(theme::page() << 8 | 0xe4)).corner_radii(px(4.0)),
        );
        let _ = line.paint(
            point(left, top),
            size * 1.4,
            gpui::TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
    }

    /// Somebody with their feet at `at`.
    fn figure(&mut self, cell: (f32, f32), look: Look, pose: Pose) {
        let at = self.view.stand(cell);
        self.glow((at.0 + 2.0, at.1 + 1.0), (32.0, 14.0), diorama::SHADOW);
        let image = people::sprite(self.region, look.0, pose, self.blur(at));
        let (size, below) = person();
        self.upright(image.clone(), at, size, below);
        self.lamplight(image.as_ref(), cell, (at.0, at.1 + below), size);
    }

    /// What the water shows of somebody.
    fn figure_in_water(&mut self, cell: (f32, f32), look: Look, pose: Pose) {
        if by_water(Coord::new(cell.0.round() as i32, cell.1.round() as i32)) {
            let at = self.view.stand(cell);
            let image = people::sprite(self.region, look.0, pose, self.blur(at));
            let (size, below) = person();
            self.reflect(image.as_ref(), at, size, below);
        }
    }

    /// Somebody who lives here. They turn to the player who comes near.
    fn resident(&mut self, cell: Coord, look: Look, player: Option<(f32, f32)>) {
        let here = (cell.x as f32, cell.y as f32);
        self.figure(here, look, Self::waiting(cell, player));
    }

    /// How somebody who lives at `cell` stands.
    fn waiting(cell: Coord, player: Option<(f32, f32)>) -> Pose {
        let here = (cell.x as f32, cell.y as f32);
        let near = player
            .map(|(x, y)| (x - here.0, y - here.1))
            .filter(|(x, y)| x.abs().max(y.abs()) < 5.0)
            .and_then(Facing::along);
        let facing = near.unwrap_or(match (cell.x * 7 + cell.y * 3) % 3 {
            0 => Facing::DownLeft,
            1 => Facing::DownRight,
            _ => Facing::Left,
        });
        Pose::standing(facing)
    }

    /// The light that glitters on the water.
    fn glitter(&mut self, cell: Coord, tile: &Tile) {
        if tile.terrain != Terrain::Water || !tile.dice.is_multiple_of(3) {
            return;
        }
        let at = self.view.middle(cell);
        let shine = (diorama::clock() * 1.4 + (tile.dice % 63) as f32 / 10.0).sin();
        if shine > 0.2 {
            let x = (tile.dice >> 9) as f32 % 30.0 - 15.0;
            let sun = diorama::mood(self.region).sun;
            self.glow((at.0 + x, at.1), (26.0 * shine, 5.0), sun << 8 | 0xe0);
        }
    }

    /// Light that falls through the leaves here and there.
    fn sunlight(&mut self, cell: Coord, tile: &Tile) {
        let at = self.view.middle(cell);
        let sun = diorama::mood(self.region).sun;
        match tile.dice % 29 {
            0 => self.glow(
                at,
                (230.0, 110.0),
                mix(sun, tile.colors.grass[0], 30) << 8 | 0x78,
            ),
            1 => self.glow(at, (260.0, 120.0), 0x0a08_2060),
            _ => {}
        }
    }

    /// A round mark on the ground, `wide` map units across.
    fn ring(&mut self, at: (f32, f32), wide: f32, color: u32) {
        let (middle, scale) = (self.spot(at), self.view.scale);
        let size = (wide * scale, wide * scale / 2.0);
        diorama::paint_at(self.window, diorama::ring(color), middle, size);
    }

    /// The shadow of what rises from a cell, away from the sun.
    fn shadow(&mut self, cell: Coord, tile: &Tile) {
        let at = self.view.middle(cell);
        let dark = diorama::SHADOW;
        if let Some((first, last)) = tile.hall {
            if last == cell {
                let size = (last.x - first.x + 1, last.y - first.y + 1);
                self.shade(self.view.middle(first), diorama::cast_block(size, 150));
            }
            return;
        }
        if tile.terrain == Terrain::Wall {
            // Walls behind each other share one shadow.
            if land().terrain(Coord::new(cell.x + 1, cell.y)) != Terrain::Wall {
                self.shade(at, diorama::cast_block((1, 1), 80));
            }
            return;
        }
        match tile.grows {
            Some(Kind::Tuft | Kind::Flowers) | None => return,
            Some(Kind::Lantern) => {
                let warm = 0xffa6_3cb0;
                self.glow((at.0, at.1 + 4.0), (210.0, 105.0), warm);
            }
            Some(_) => {}
        }
        let Some((image, at, size, below)) = self.growth(cell, tile, false) else {
            return;
        };
        self.glow(
            (at.0 + 4.0, at.1 + 1.0),
            (size.0 * 0.5, size.0 * 0.22),
            dark,
        );
        self.cast(image.as_ref(), at, size, below);
    }

    /// The picture of what grows on a cell, the point of the ground it stands
    /// on, its size, and how much of it lies below that point.
    #[expect(clippy::type_complexity, reason = "only the two callers see it")]
    fn growth(
        &self,
        cell: Coord,
        tile: &Tile,
        faint: bool,
    ) -> Option<(Option<Arc<RenderImage>>, (f32, f32), (f32, f32), f32)> {
        let kind = tile.grows?;
        let at = self.view.middle(cell);
        let blur = self.blur(at);
        let Some(sheet) = kind.sheet() else {
            let image = match kind {
                Kind::Lantern => {
                    let image = buildings::landmark(
                        tile.region,
                        "lantern",
                        Finish {
                            blur,
                            ..Finish::default()
                        },
                    );
                    let (size, below) = buildings::LANTERN;
                    return Some((image, at, size, below));
                }
                _ => scenery::mushrooms(tile.region, tile.dice / 7 % 3, blur),
            };
            return Some((image, at, (scenery::WIDE, scenery::HIGH), scenery::FOOT));
        };
        let (x, y) = strayed(kind, tile.dice);
        let flat = center((cell.x as f32, cell.y as f32));
        let at = self.view.lay((flat.0 + x, flat.1 + y));
        let variant = (tile.dice >> 10) % plants::variants(sheet);
        let image = plants::picture(tile.region, sheet, variant, tile.tint, faint, blur);
        let (wide, high, below) = plants::size(sheet);
        Some((image, at, (wide as f32, high as f32), below as f32))
    }

    /// The banner of the side that leads the region, if one does.
    fn banner(&mut self, region: &'static str, at: (f32, f32)) {
        let Some(side) = leader(region) else {
            return;
        };
        let number = SIDES.iter().position(|s| s == side).unwrap_or_default();
        let image = scenery::banner(region, number as u32, side.color, self.blur(at));
        self.upright(image, at, (scenery::WIDE, scenery::HIGH), scenery::FOOT);
    }

    /// What rises from a cell.
    ///
    /// `seen` is where the player and the places near them stand. What would hide
    /// one of them is faint.
    fn scenery(&mut self, cell: Coord, tile: &Tile, seen: &[(f32, f32)]) {
        let at = self.view.middle(cell);
        if let Some((first, last)) = tile.hall {
            self.hall(cell, first, last, &tile.colors, seen);
            return;
        }
        if tile.terrain == Terrain::Wall {
            let faint = hides(at, seen, 36.0, 92.0);
            let Palette { wall, roof, .. } = tile.colors;
            let window = tile.dice.is_multiple_of(3);
            let image = {
                let own = |x, y| land().terrain(Coord::new(cell.x + x, cell.y + y));
                let near = (0..9)
                    .filter(|i| own(i % 3 - 1, i / 3 - 1) == Terrain::Wall)
                    .fold(0, |all, i| all | 1 << i);
                let paint = buildings::Paint {
                    walls: wall[0],
                    roof,
                };
                let finish = Finish {
                    faint,
                    blur: self.blur(at),
                    ..Finish::default()
                };
                buildings::wing(self.region, near, window, paint, finish)
            };
            let foot = (at.0, at.1 + HALF_H);
            self.sprite(image.clone(), foot, buildings::WING);
            let here = (cell.x as f32, cell.y as f32);
            if !faint {
                self.lamplight(image.as_ref(), here, foot, buildings::WING);
            }
            return;
        }
        let faint = hides(at, seen, 56.0, 140.0);
        let Some((image, at, size, below)) = self.growth(cell, tile, faint) else {
            return;
        };
        let foot = (at.0, at.1 + below);
        self.sprite(image.clone(), foot, size);
        if tile.grows == Some(Kind::Lantern) {
            self.banner(tile.region, (at.0 + 21.0, at.1 + 5.0));
        }
        if !faint && tile.grows != Some(Kind::Lantern) {
            self.lamplight(image.as_ref(), (cell.x as f32, cell.y as f32), foot, size);
        }
        if tile.grows == Some(Kind::Ember) {
            // Fire under the stone.
            let glow = (diorama::clock() * 1.1 + tile.dice as f32 % 6.0).sin() * 10.0;
            self.glow((at.0, at.1 + 2.0), (96.0 + glow, 40.0), 0xff6a_24b0);
        }
    }

    /// The picture of a hall, the middle of its lower edge, and its size.
    fn building(
        &self,
        first: Coord,
        last: Coord,
        colors: &Palette,
        faint: bool,
    ) -> (Option<Arc<RenderImage>>, (f32, f32), (f32, f32)) {
        let size = (last.x - first.x + 1, last.y - first.y + 1);
        let start = self.view.middle(first);
        let shrine = buildings::is_shrine(land().zone(first).id, size);
        let (wide, high, under) = buildings::hall_size(size, shrine);
        let left = start.0 - size.1 as f32 * HALF_W - buildings::EAVES;
        let foot = (left + wide / 2.0, start.1 - under + high);
        let finish = Finish {
            faint,
            blur: self.blur(foot),
            ..Finish::default()
        };
        let paint = buildings::Paint {
            walls: colors.wall[0],
            roof: colors.roof,
        };
        let image = buildings::hall(self.region, size, shrine, paint, finish);
        (image, foot, (wide, high))
    }

    /// The part of a hall that stands in front at this cell. Everybody is drawn
    /// from the back to the front, so a hall is painted in upright strips, each
    /// at the time of the nearest cell in it.
    fn hall(
        &mut self,
        cell: Coord,
        first: Coord,
        last: Coord,
        colors: &Palette,
        seen: &[(f32, f32)],
    ) {
        let (image, foot, (wide, high)) = self.building(first, last, colors, false);
        // Whoever walks behind it is seen through it.
        let front = self.view.middle(last);
        let faint = seen.iter().any(|&(x, y)| {
            let beside = (x - foot.0).abs();
            beside < wide / 2.0 && (foot.1 - high..front.1 - beside / 2.0).contains(&y)
        });
        let image = match faint {
            true => self.building(first, last, colors, true).0,
            false => image,
        };
        // The lantern nearest to one of its corners lights it.
        let corners = [
            Coord::new(first.x, last.y),
            last,
            Coord::new(last.x, first.y),
        ];
        let light = corners
            .into_iter()
            .find_map(lantern)
            .filter(|_| !faint)
            .and_then(|lamp| {
                let image = image.as_ref()?;
                let turn = buildings::turn(image)?;
                self.shape_light(image, &turn, lamp, foot, (wide, high))
            });
        let far = buildings::EAVES + diorama::PAD as f32;
        let mut strips = Vec::new();
        // Two cells ahead of its turn, because a tree in front reaches over the
        // strips beside its own.
        const AHEAD: i32 = 2;
        let due = |at: i32, first: i32, last: i32| {
            let from = if at == first { first } else { at + AHEAD };
            from..=(at + AHEAD).min(last)
        };
        if cell.y == last.y {
            for at in due(cell.x, first.x, last.x) {
                let x = center((at as f32, last.y as f32)).0;
                let over = if at == first.x { far } else { 0.0 };
                strips.push((x - HALF_W - over, x));
            }
        }
        if cell.x == last.x {
            for at in due(cell.y, first.y, last.y) {
                let x = center((last.x as f32, at as f32)).0;
                let over = if at == first.y { far } else { 0.0 };
                strips.push((x, x + HALF_W + over));
            }
        }
        for (from, to) in strips {
            let (from, to) = (self.spot((from, 0.0)).0, self.spot((to, 0.0)).0);
            let mask = Bounds::new(
                point(px(from), self.bounds.origin.y),
                gpui::size(px(to - from), self.bounds.size.height),
            );
            let mask = ContentMask { bounds: mask };
            let (middle, scale) = (self.spot((foot.0, foot.1 - high / 2.0)), self.view.scale);
            let pad = diorama::PAD as f32 * 2.0;
            let size = ((wide + pad) * scale, (high + pad) * scale);
            let (image, light) = (image.clone(), light.clone());
            self.window.with_content_mask(Some(mask), |window| {
                diorama::paint_at(window, image, middle, size);
                diorama::paint_at(window, light, middle, size);
            });
        }
    }

    /// Everything that stands by the water, upside down in it.
    fn reflections(&mut self, cells: &[(Coord, Tile)], figures: &[Figure]) {
        for (cell, tile) in cells {
            if tile.terrain == Terrain::Water {
                continue;
            }
            if let Some((first, last)) = tile.hall {
                let around = (0..4).any(|i| {
                    by_water(Coord::new(last.x + i, last.y))
                        || by_water(Coord::new(first.x, last.y + i))
                });
                if last == *cell && around {
                    let (image, foot, size) = self.building(first, last, &tile.colors, false);
                    // Its walls meet the water at the corner nearest to it.
                    self.reflect(image.as_ref(), foot, size, 0.0);
                }
                continue;
            }
            if !by_water(*cell) {
                continue;
            }
            if let Some(place) = land()
                .place_at(*cell)
                .filter(|_| tile.terrain == Terrain::Place)
                && !matches!(place.kind, PlaceKind::Landmark)
            {
                let player = figures.iter().find(|f| f.own).map(|f| f.at);
                let here = (cell.x as f32, cell.y as f32);
                self.figure_in_water(here, Look::of_place(place), Self::waiting(*cell, player));
            }
            if !matches!(tile.grows, Some(Kind::Tuft))
                && let Some((image, at, size, below)) = self.growth(*cell, tile, false)
            {
                self.reflect(image.as_ref(), at, size, below);
            }
        }
        for f in figures {
            self.figure_in_water(f.at, f.look, f.pose);
        }
    }

    fn floor(&mut self, cells: &[(Coord, Tile)], clearing: Option<Clearing>, figures: &[Figure]) {
        let View { origin, scale, .. } = self.view;
        // Until the ground is painted, it has its plain colour.
        let plain = cells.get(cells.len() / 2).map(|(_, t)| t.colors.grass[0]);
        let plain = gpui::fill(
            self.bounds,
            rgb(diorama::in_this_light(
                plain.unwrap_or(theme::NIGHT),
                0xffe4bc,
            )),
        );
        self.window.paint_quad(plain);
        // The water lets the sky through, and what stands beside it.
        let water = cells.get(cells.len() / 2).map(|(_, t)| t.colors.water[0]);
        let mood = diorama::mood(self.region);
        let sky = mix(water.unwrap_or(theme::NIGHT), mood.sun, 22);
        let sky = diorama::in_this_light(sky, mood.sun);
        ground::show_sky(self.bounds, origin, scale, clearing, sky, self.window);
        self.reflections(cells, figures);
        ground::show(self.bounds, origin, scale, clearing, self.window, self.cx);
        for (cell, tile) in cells {
            self.glitter(*cell, tile);
            self.sunlight(*cell, tile);
        }
        for (cell, tile) in cells {
            self.shadow(*cell, tile);
        }
    }

    /// The light of lanterns, over everything near them.
    fn lamps(&mut self, cells: &[(Coord, Tile)]) {
        if !theme::is_dark() {
            return;
        }
        for (cell, tile) in cells {
            let at = self.view.middle(*cell);
            if tile.grows == Some(Kind::Lantern) {
                let flicker = (diorama::clock() * 2.3 + tile.dice as f32 % 7.0).sin() * 6.0;
                let light = match leader(tile.region) {
                    Some(side) => mix(0xffb04a, mix(side.color, 0xffffff, 30), 70),
                    None => 0xffb04a,
                };
                self.glow(
                    (at.0, at.1 - FLAME),
                    (118.0 + flicker, 118.0 + flicker),
                    light << 8 | 0xd8,
                );
                self.glow((at.0, at.1 - FLAME), (34.0, 34.0), 0xfff0_c0ff);
            }
        }
    }

    /// A landmark with its shadow, lit by the lantern nearest to it.
    fn landmark(
        &mut self,
        image: Option<Arc<RenderImage>>,
        cell: Coord,
        (size, below): buildings::Size,
    ) {
        let at = self.view.middle(cell);
        self.upright(image.clone(), at, size, below);
        let here = (cell.x as f32, cell.y as f32);
        self.lamplight(image.as_ref(), here, (at.0, at.1 + below), size);
    }

    fn place(
        &mut self,
        cell: Coord,
        place: &Place,
        colors: &Palette,
        player: Option<(f32, f32)>,
        seen: &[(f32, f32)],
    ) {
        let at = self.view.middle(cell);
        match place.kind {
            PlaceKind::Person => self.resident(cell, Look::of_place(place), player),
            PlaceKind::Encounter { .. } => {
                self.glow(
                    at,
                    (74.0, 37.0),
                    if theme::is_dark() {
                        0x3a0c_1eff
                    } else {
                        0xffd9_d6a0
                    },
                );
                self.ring(at, 66.0, theme::foe() << 8 | 0xff);
                self.resident(cell, Look::of_place(place), player);
            }
            PlaceKind::Landmark => match place.id {
                "shrine_torii" => {
                    // People are seen under its beams and over them.
                    let crossed = seen.iter().any(|(x, y)| {
                        (at.0 - x).abs() < 84.0 && (30.0..108.0).contains(&(at.1 - y))
                    });
                    let image = buildings::landmark(
                        self.region,
                        "torii",
                        Finish {
                            faint: crossed,
                            blur: self.blur(at),
                            ..Finish::default()
                        },
                    );
                    self.landmark(image, cell, buildings::TORII);
                }
                "netherworld_tree" => {
                    let (wide, high, below) = plants::GREAT;
                    let blur = self.blur(at);
                    let tint = colors.tint();
                    let image = plants::picture(self.region, "great", 0, tint, false, blur);
                    self.upright(image, at, (wide as f32, high as f32), below as f32);
                }
                "shrine_donation_box" => {
                    let image = buildings::landmark(
                        self.region,
                        "box",
                        Finish {
                            blur: self.blur(at),
                            ..Finish::default()
                        },
                    );
                    self.landmark(image, cell, buildings::BOX);
                }
                "forest_mushrooms" => {
                    let image = scenery::mushrooms(self.region, 2, self.blur(at));
                    self.upright(image, at, (scenery::WIDE, scenery::HIGH), scenery::FOOT);
                }
                id => {
                    let (name, size) = match id {
                        "village_statue" | "muenzuka_graves" => ("stone", buildings::STONE),
                        _ => ("sign", buildings::SIGN),
                    };
                    let image = buildings::landmark(
                        self.region,
                        name,
                        Finish {
                            blur: self.blur(at),
                            ..Finish::default()
                        },
                    );
                    self.landmark(image, cell, size);
                }
            },
        }
    }
}

/// Paint the land inside `bounds` with everyone in it. `hover` is the cell a
/// click would walk to.
pub fn paint(
    bounds: Bounds<Pixels>,
    view: View,
    figures: Vec<Figure>,
    hover: Option<Coord>,
    window: &mut Window,
    cx: &mut App,
) {
    paint_land(bounds, view, figures, hover, true, window, cx);
}

/// The land of a region as the picture behind a screen, which must be
/// `relative`. The view sways a little. "title" is the shrine from nearer, to the
/// right of the middle, where the title leaves room for it.
pub fn vista(region: &str) -> impl IntoElement + use<> {
    let (camera, zoom, spot) = match hakurei_content::find_zone(region) {
        None => (SHRINE_CELL, 2.0, (0.68, 0.46)),
        Some(zone) => {
            let place = zone.places.first();
            (
                place.map_or(SHRINE_CELL, |p| zone.cell(p.pos)),
                1.6,
                (0.5, 0.5),
            )
        }
    };
    gpui::canvas(
        |_, window, _| window.request_animation_frame(),
        move |bounds, _, window, cx| {
            let t = diorama::clock();
            let camera = (
                camera.x as f32 + (t * 0.11).sin() * 0.45,
                camera.y as f32 + (t * 0.083).cos() * 0.45,
            );
            let view = View::near(camera, bounds, zoom, spot);
            let mask = ContentMask { bounds };
            window.with_content_mask(Some(mask), |window| {
                paint_land(bounds, view, Vec::new(), None, false, window, cx);
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn paint_land(
    bounds: Bounds<Pixels>,
    view: View,
    figures: Vec<Figure>,
    hover: Option<Coord>,
    named: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let middle = view.cell(bounds.center());
    let region = land().zone(middle).id;
    let mut pen = Pen {
        view,
        bounds,
        region,
        window,
        cx,
    };
    let cells: Vec<(Coord, Tile)> = view.cells(bounds).map(|cell| (cell, tile(cell))).collect();
    pen.floor(&cells, None, &figures);
    if let Some(cell) = hover {
        pen.ring(pen.view.middle(cell), 52.0, 0xffff_ff90);
    }
    let depth = |f: &Figure| f.at.0 + f.at.1;
    let player = figures.iter().find(|f| f.own).map(|f| f.at);
    // Whoever is near enough to talk to, or to walk to, must be seen as well.
    let near = |cell: &Coord| {
        player.is_some_and(|(x, y)| (cell.x as f32 - x).hypot(cell.y as f32 - y) < 7.0)
    };
    let seen: Vec<_> = player
        .into_iter()
        .chain(
            places()
                .filter(|(cell, _)| near(cell))
                .map(|(cell, _)| (cell.x as f32, cell.y as f32)),
        )
        .map(|at| view.stand(at))
        .collect();
    let mut figures = figures;
    figures.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
    let mut names = Vec::new();
    let mut waiting = figures.into_iter().peekable();
    let mut draw = |pen: &mut Pen, f: Figure| {
        let at = view.stand(f.at);
        if f.own {
            pen.ring(at, 44.0, theme::GOLD << 8 | 0xe0);
        }
        pen.figure(f.at, f.look, f.pose);
        if let Some(name) = f.name {
            names.push(((at.0, at.1 - 54.0), name));
        }
    };
    // From the back to the front, so that a tree hides who stands behind it.
    let land = land();
    // Not only near a place, but on its cell.
    let place_on = |cell: Coord| match land.terrain(cell) {
        Terrain::Place => land.place_at(cell),
        _ => None,
    };
    let mut row = i32::MIN;
    for (cell, tile) in &cells {
        if row != cell.x + cell.y {
            row = cell.x + cell.y;
            pen.mist(row);
        }
        while let Some(f) = waiting.next_if(|f| depth(f) < (cell.x + cell.y) as f32 - 0.5) {
            draw(&mut pen, f);
        }
        pen.scenery(*cell, tile, &seen);
        if let Some(place) = place_on(*cell) {
            let at = view.middle(*cell);
            pen.banner(tile.region, (at.0 - 38.0, at.1 - 5.0));
            pen.place(*cell, place, &tile.colors, player, &seen);
        }
    }
    for f in waiting {
        draw(&mut pen, f);
    }
    // The barrier is a mist that nobody comes back from.
    let (width, height) = land.size();
    for (Coord { x, y }, ..) in &cells {
        let inside = (*x).min(*y).min(width - 1 - x).min(height - 1 - y);
        if inside < 6 {
            let mist = ((6 - inside) * 34).min(250) as u32;
            let at = view.middle(Coord::new(*x, *y));
            pen.glow((at.0, at.1 - 24.0), (190.0, 95.0), 0xc9cbe0 << 8 | mist);
        }
    }
    pen.clouds();
    pen.lamps(&cells);
    pen.leaves();
    diorama::atmosphere(region, bounds, pen.window);
    diorama::motes(region, bounds, pen.window);
    if !named {
        return;
    }
    for (cell, place) in cells.iter().filter_map(|(c, _)| Some((c, place_on(*c)?))) {
        let at = view.middle(*cell);
        let (above, color) = match place.kind {
            PlaceKind::Person => (-60.0, theme::ink()),
            PlaceKind::Encounter { .. } => (-60.0, theme::foe()),
            PlaceKind::Landmark if place.id == "netherworld_tree" => (-246.0, theme::soft()),
            PlaceKind::Landmark if place.id == "shrine_torii" => (30.0, theme::soft()),
            PlaceKind::Landmark => (-54.0, theme::soft()),
        };
        pen.label((at.0, at.1 + above), place.name.into(), color);
    }
    for (at, name) in names {
        pen.label(at, name, theme::ally());
    }
}

/// Paint the land around a battle, which takes the ground around `middle`.
/// `corner` is where the board begins in the window.
pub fn paint_stage(
    bounds: Bounds<Pixels>,
    board: Board,
    corner: gpui::Point<Pixels>,
    middle: Coord,
    window: &mut Window,
    cx: &mut App,
) {
    let first = Coord::new(middle.x - board.width / 2, middle.y - board.height / 2);
    let scale = board.tile_w / (HALF_W * 2.0);
    let arena = Arena {
        first,
        size: (board.width, board.height),
    };
    let (x, y) = center((first.x as f32, first.y as f32));
    let y = y - relief::height((first.x as f32, first.y as f32), Some(arena));
    let (cx0, cy0) = board.center(0, 0);
    let origin = (
        f32::from(corner.x) + cx0 - x * scale,
        f32::from(corner.y) + cy0 - y * scale,
    );
    let view = View {
        origin,
        scale,
        arena: Some(arena),
    };
    let region = land().zone(middle).id;
    let mut pen = Pen {
        view,
        bounds,
        region,
        window,
        cx,
    };
    let cells: Vec<_> = view.cells(bounds).map(|cell| (cell, tile(cell))).collect();
    let clearing = Clearing {
        arena,
        cover: match region {
            "scarlet_devil_mansion" => Cover::Deck,
            "netherworld" | "former_hell" => Cover::Road,
            _ => Cover::Grass,
        },
    };
    pen.floor(&cells, Some(clearing), &[]);
    let mut row = i32::MIN;
    for (cell, tile) in &cells {
        if row != cell.x + cell.y {
            row = cell.x + cell.y;
            pen.mist(row);
        }
        let (x, y) = (cell.x - first.x, cell.y - first.y);
        let within = |v: i32, last: i32, more: i32| (-1..last + more).contains(&v);
        // Nothing stands on the board, or so near in front that it hides it.
        if within(x, board.width, 5) && within(y, board.height, 5) {
            continue;
        }
        pen.scenery(*cell, tile, &[]);
    }
    pen.clouds();
    pen.lamps(&cells);
    pen.leaves();
    diorama::atmosphere(region, bounds, pen.window);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_finds_the_cell_that_was_drawn_there() {
        for (width, height) in [(1280.0, 720.0), (640.0, 900.0), (3840.0, 2160.0)] {
            let origin = point(px(12.0), px(30.0));
            let bounds = Bounds::new(origin, gpui::size(px(width), px(height)));
            let camera = (SHRINE_CELL.x as f32 + 0.4, SHRINE_CELL.y as f32);
            let view = View::around(camera, bounds);
            let painted: Vec<_> = view.cells(bounds).collect();
            assert!(painted.contains(&SHRINE_CELL));
            assert!(painted.len() < 1600, "{} cells", painted.len());
            for (x, y) in [
                (0.0, 0.0),
                (0.99, 0.0),
                (0.0, 0.99),
                (0.99, 0.99),
                (0.3, 0.6),
            ] {
                let at = origin + point(px(width * x), px(height * y));
                let cell = view.cell(at);
                assert!(painted.contains(&cell), "a hole at {at:?}");
                let (left, top) = view.middle(cell);
                let middle = point(
                    px(view.origin.0 + left * view.scale),
                    px(view.origin.1 + top * view.scale),
                );
                assert_eq!(view.cell(middle), cell);
                let off = middle - at;
                let near = (HALF_W * view.scale, HALF_H * 3.0 * view.scale);
                assert!(f32::from(off.x).abs() <= near.0 + 1.0, "{off:?}");
                assert!(f32::from(off.y).abs() <= near.1 + 1.0, "{off:?}");
            }
        }
    }
}
