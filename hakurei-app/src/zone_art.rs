//! Paints the part of the land around the player: the ground, what stands on it,
//! and the people walking there. The land is drawn from flat shapes, so a new
//! zone needs no image files. The people are the figures in `art`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Hsla, PathBuilder, Pixels, RenderImage, SharedString, TextRun,
    Window, point, px, rgb,
};
use hakurei_content::{Place, PlaceKind, Terrain, ZONES, land};
use hakurei_core::world::grid::Coord;

use crate::board::Board;
use crate::diorama::{self, Finish};
use crate::scenery::{self, Ground, Kind, Tint, mix};
use crate::{art, theme};

/// Size of one cell on the map before scaling (2:1, isometric-view.md).
const HALF_W: f32 = 32.0;
const HALF_H: f32 = 16.0;
/// How tall somebody stands on it.
const FIGURE_HEIGHT: f32 = 62.0;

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

    /// The land at dusk, so that the people and the exits stand out from it.
    fn at_dusk(self) -> Self {
        let dim = |color: u32| mix(color, 0x2c2458, 28);
        Self {
            grass: self.grass.map(dim),
            path: dim(self.path),
            floor: dim(self.floor),
            flowers: mix(self.flowers, 0x2c2458, 10),
            water: self.water.map(dim),
            leaves: self.leaves.map(dim),
            trunk: dim(self.trunk),
            rock: self.rock.map(dim),
            wall: self.wall.map(dim),
            roof: dim(self.roof),
        }
    }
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
pub enum Look {
    /// A figure from `art`.
    Known(&'static str),
    /// Another player, in a robe of this colour.
    Traveller(u32),
}

impl Look {
    /// The character the player chose.
    pub fn of_class(class: u32) -> Self {
        Self::Known(art::class_name(class).unwrap_or("reimu"))
    }

    /// Another player. The same name always looks the same.
    pub fn of_player(subject: &str) -> Self {
        const ROBES: [u32; 6] = [0x6f8fd6, 0x7bb274, 0xc98bd0, 0xd9a14e, 0x5fb3b3, 0xb0b4c4];
        let hash = subject
            .bytes()
            .fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
        Self::Traveller(ROBES[hash % ROBES.len()])
    }

    fn of_place(place: &Place) -> Self {
        Self::Known(match place.id {
            "shrine_reimu" => "reimu",
            "forest_marisa" => "marisa",
            "forest_alice" => "alice",
            "village_school" => "keine",
            "village_archive" => "akyuu",
            "mansion_hall" | "bamboo_thicket" => "remilia",
            "mansion_library" => "patchouli",
            "mansion_gate" => "meiling",
            "mountain_moriya" => "sanae",
            "mountain_aya" => "aya",
            "mountain_nitori" => "nitori",
            "bamboo_guide" => "mokou",
            "netherworld_steps" => "youmu",
            "hell_yuugi" => "yuugi",
            "hell_satori" => "satori",
            "muenzuka_ferry" => "komachi",
            "lake_ice" => "cirno",
            _ => "fairy",
        })
    }
}

/// Somebody on the map, at a position between cells while they walk.
pub struct Figure {
    pub at: (f32, f32),
    /// How far their step has lifted them off the ground.
    pub hop: f32,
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
}

impl View {
    /// Look at `camera`, a position in the land, from the middle of `bounds`.
    pub fn around(camera: (f32, f32), bounds: Bounds<Pixels>) -> Self {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        // A larger window shows the land larger, and only a little more of it.
        let scale = (height / 720.0).max(width / 1280.0).clamp(0.6, 3.0) * 1.35;
        let (x, y) = center(camera);
        Self {
            origin: (
                f32::from(bounds.origin.x) + width / 2.0 - x * scale,
                f32::from(bounds.origin.y) + height / 2.0 - y * scale,
            ),
            scale,
        }
    }

    /// The cells to paint for `bounds`, from the back to the front.
    fn cells(&self, bounds: Bounds<Pixels>) -> impl Iterator<Item = Coord> + use<> {
        // The cherry tree rises this far above its cell.
        const TALLEST: f32 = 110.0;
        let across = |x: Pixels| (f32::from(x) - self.origin.0) / self.scale / HALF_W;
        let down = |y: Pixels, more| ((f32::from(y) - self.origin.1) / self.scale + more) / HALF_H;
        let (left, right) = (across(bounds.left()), across(bounds.right()));
        let (top, bottom) = (down(bounds.top(), 0.0), down(bounds.bottom(), TALLEST));
        let (left, right) = (left.floor() as i32 - 1, right.ceil() as i32 + 1);
        (top.floor() as i32 - 1..=bottom.ceil() as i32 + 1).flat_map(move |sum| {
            (left..=right)
                .filter(move |across| (sum + across) % 2 == 0)
                .map(move |across| Coord::new((sum + across) / 2, (sum - across) / 2))
        })
    }

    /// The cell that a player means with a point of the window: the one of the
    /// place drawn there, which may rise above other cells, or the ground.
    pub fn pick(&self, at: gpui::Point<Pixels>) -> Coord {
        let x = (f32::from(at.x) - self.origin.0) / self.scale;
        let y = (f32::from(at.y) - self.origin.1) / self.scale;
        places()
            .map(|(cell, _)| cell)
            .filter(|cell| {
                let (cx, cy) = center((cell.x as f32, cell.y as f32));
                (x - cx).abs() < 16.0 && (-FIGURE_HEIGHT..6.0).contains(&(y - cy))
            })
            // The one in front.
            .max_by_key(|cell| cell.x + cell.y)
            .unwrap_or_else(|| self.cell(at))
    }

    /// The cell under a point of the window.
    fn cell(&self, at: gpui::Point<Pixels>) -> Coord {
        let x = (f32::from(at.x) - self.origin.0) / self.scale / HALF_W;
        let y = (f32::from(at.y) - self.origin.1) / self.scale / HALF_H;
        Coord::new(
            ((y + x) / 2.0).round() as i32,
            ((y - x) / 2.0).round() as i32,
        )
    }
}

/// Every place and its cell in the land.
pub fn places() -> impl Iterator<Item = (Coord, &'static Place)> {
    ZONES
        .iter()
        .flat_map(|zone| zone.places.iter().map(|p| (zone.cell(p.pos), p)))
}

/// The colour of a cell on the map of Gensokyo.
pub fn map_color(cell: Coord) -> u32 {
    let colors = palette(land().zone(cell).id).at_dusk();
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
    /// The sides (north-east first, then clockwise) where the terrain ends.
    rims: u8,
    /// A number that is always the same for a cell and tells it from others.
    dice: u32,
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

fn dice(cell: Coord) -> u32 {
    let mixed =
        (cell.x as u32).wrapping_mul(0x9e37_79b1) ^ (cell.y as u32).wrapping_mul(0x85eb_ca6b);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed ^ (mixed >> 13)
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
        let own = palette(region).at_dusk();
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
        let around = around.map(|(x, y)| palette(land.zone(beside(x, y)).id).at_dusk());
        let colors = Palette::average(&around);

        let same = |other: Terrain| match terrain {
            Terrain::Path => !matches!(other, Terrain::Grass | Terrain::Flowers),
            // A bridge crosses the water without a shore.
            _ => matches!(other, Terrain::Water | Terrain::Path | Terrain::Floor),
        };
        let rims = [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .enumerate()
            .filter(|(_, (x, y))| !same(land.terrain(beside(*x, *y))))
            .fold(0, |rims, (side, _)| rims | 1 << side);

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
            tint: Tint {
                leaves: own.leaves,
                trunk: own.trunk,
                rock: own.rock,
                flowers: own.flowers,
            },
            grows,
            hall: (terrain == Terrain::Wall).then(|| hall(cell)).flatten(),
            rims,
            dice,
        }
    }
}

/// The first and the last cell of the building at `cell`, if it is a solid block
/// that one roof can cover.
fn hall(cell: Coord) -> Option<(Coord, Coord)> {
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
    (solid && alone && b.x > a.x && b.y > a.y).then_some((a, b))
}

/// The kind of tree that stands in a region.
fn tree(region: &str, dice: u32) -> Kind {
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

/// A character as pixel art, as tall as they stand on the land.
pub fn pixel_figure(region: &'static str, name: &str, blur: u8) -> Option<Arc<RenderImage>> {
    let (name, svg) = art::figure_svg(name)?;
    let finish = Finish {
        blur,
        ..Finish::default()
    };
    diorama::sprite(region, name, 0, FIGURE_HEIGHT as u32, finish, || svg.into())
}

/// The middle of a cell in map units.
fn center((x, y): (f32, f32)) -> (f32, f32) {
    ((x - y) * HALF_W, (x + y) * HALF_H)
}

impl Pen<'_> {
    /// Fill a polygon given by its offsets from `at`.
    fn shape(&mut self, at: (f32, f32), points: &[(f32, f32)], color: impl Into<Hsla>) {
        let View { origin, scale } = self.view;
        let points: Vec<_> = points
            .iter()
            .map(|(x, y)| {
                point(
                    px(origin.0 + (at.0 + x) * scale),
                    px(origin.1 + (at.1 + y) * scale),
                )
            })
            .collect();
        let mut path = PathBuilder::fill();
        path.add_polygon(&points, true);
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color.into());
        }
    }

    fn oval(&mut self, at: (f32, f32), (rx, ry): (f32, f32), color: impl Into<Hsla>) {
        let points: Vec<_> = (0..20)
            .map(|i| {
                let angle = i as f32 / 20.0 * std::f32::consts::TAU;
                (rx * angle.cos(), ry * angle.sin())
            })
            .collect();
        self.shape(at, &points, color);
    }

    fn diamond(&mut self, at: (f32, f32), size: f32, color: impl Into<Hsla>) {
        let (w, h) = (HALF_W * size, HALF_H * size);
        self.shape(at, &[(0.0, -h), (w, 0.0), (0.0, h), (-w, 0.0)], color);
    }

    /// Where a point of the map lies in the window.
    fn spot(&self, at: (f32, f32)) -> (f32, f32) {
        let View { origin, scale } = self.view;
        (origin.0 + at.0 * scale, origin.1 + at.1 * scale)
    }

    fn blur(&self, at: (f32, f32)) -> u8 {
        diorama::blur_at(self.spot(at).1, self.bounds)
    }

    /// Pixel art of `size` map units with the middle of its lower edge at `foot`.
    fn sprite(
        &mut self,
        image: Option<Arc<RenderImage>>,
        foot: (f32, f32),
        (wide, high): (f32, f32),
    ) {
        const PAD: f32 = diorama::PAD as f32;
        let middle = self.spot((foot.0, foot.1 - high / 2.0));
        let scale = self.view.scale;
        let size = ((wide + PAD * 2.0) * scale, (high + PAD * 2.0) * scale);
        diorama::paint_at(self.window, image, middle, size);
    }

    /// Light or shadow around `at`, of a colour and its strength.
    fn glow(&mut self, at: (f32, f32), (wide, high): (f32, f32), color: u32) {
        let (middle, scale) = (self.spot(at), self.view.scale);
        let image = diorama::glow_of(color);
        diorama::paint_at(self.window, image, middle, (wide * scale, high * scale));
    }

    /// A box that fills a cell, `height` high: left side, right side, top.
    fn block(&mut self, at: (f32, f32), height: f32, [left, right, top]: [u32; 3]) {
        let (w, h, up) = (HALF_W, HALF_H, -height);
        let west = [(-w, 0.0), (0.0, h), (0.0, h + up), (-w, up)];
        let east = [(0.0, h), (w, 0.0), (w, up), (0.0, h + up)];
        self.shape(at, &west, rgb(left));
        self.shape(at, &east, rgb(right));
        self.diamond((at.0, at.1 + up), 1.0, rgb(top));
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
        let View { origin, scale } = self.view;
        let left = px(origin.0 + at.0 * scale) - line.width / 2.0;
        let top = px(origin.1 + at.1 * scale) - size;
        let plate = Bounds::new(
            point(left - px(5.0), top - px(2.0)),
            gpui::size(line.width + px(10.0), size * 1.4 + px(4.0)),
        );
        self.window.paint_quad(
            gpui::fill(plate, gpui::rgba(theme::NIGHT << 8 | 0xc8)).corner_radii(px(4.0)),
        );
        let _ = line.paint(point(left, top), size * 1.4, self.window, self.cx);
    }

    /// Somebody with their feet at `at`, lifted off the ground by `hop`.
    fn figure(&mut self, at: (f32, f32), look: Look, hop: f32) {
        self.glow((at.0 + 5.0, at.1 + 2.0), (66.0, 30.0), diorama::SHADOW);
        let feet = (at.0, at.1 + 3.0 - hop);
        match look {
            Look::Known(name) => {
                let image = pixel_figure(self.region, name, self.blur(at));
                self.sprite(image, feet, (FIGURE_HEIGHT * 0.75, FIGURE_HEIGHT));
            }
            Look::Traveller(robe) => self.traveller(feet, robe),
        }
    }

    /// A stranger in a wide straw hat, with the same ink outline as the figures.
    fn traveller(&mut self, at: (f32, f32), robe: u32) {
        let ink = rgb(theme::SUMI);
        let body = |out: f32| {
            [
                (-6.0 - out, -30.0),
                (6.0 + out, -30.0),
                (13.0 + out, out - 1.0),
                (-13.0 - out, out - 1.0),
            ]
        };
        self.shape(at, &body(1.2), ink);
        self.shape(at, &body(0.0), rgb(robe));
        let shade = [(2.0, -30.0), (6.0, -30.0), (13.0, -1.0), (5.0, -1.0)];
        self.shape(at, &shade, gpui::rgba(0x2a223038));
        let face = (at.0, at.1 - 36.0);
        self.oval(face, (11.2, 11.2), ink);
        self.oval(face, (10.0, 10.0), rgb(0xf6ddc8));
        for x in [-4.0, 4.0] {
            self.oval((face.0 + x, face.1 + 2.0), (1.3, 2.0), ink);
        }
        let hat = |out: f32| {
            [
                (-19.0 - out * 2.0, -38.0 + out),
                (0.0, -56.0 - out),
                (19.0 + out * 2.0, -38.0 + out),
            ]
        };
        self.shape(at, &hat(1.2), ink);
        self.shape(at, &hat(0.0), rgb(0xd9b878));
    }

    fn ground(&mut self, cell: Coord, tile: &Tile) {
        let at = center((cell.x as f32, cell.y as f32));
        let colors = &tile.colors;
        let color = match tile.terrain {
            Terrain::Path => colors.path,
            Terrain::Floor | Terrain::Wall => colors.floor,
            Terrain::Water => colors.water[0],
            Terrain::Rock => mix(colors.grass[0], colors.rock[1], 45),
            _ => colors.grass[(tile.dice.is_multiple_of(3)) as usize],
        };
        // A little larger than the cell, so that no seams show.
        self.diamond(at, 1.03, rgb(color));
        // Where the neighbours are something else, the edge shows it.
        let (deep, rim) = match tile.terrain {
            Terrain::Water => (0.1, mix(colors.water[1], 0xe8f0ff, 25)),
            Terrain::Path => (0.07, mix(colors.path, colors.grass[0], 55)),
            _ => return,
        };
        let (w, h) = (HALF_W * 1.02, HALF_H * 1.02);
        let corners = [(0.0, -h), (w, 0.0), (0.0, h), (-w, 0.0)];
        for side in (0..4).filter(|side| tile.rims & (1 << side) != 0) {
            let (a, b) = (corners[side], corners[(side + 1) % 4]);
            // Inwards along the next side, so that the edges of two cells join.
            let next = corners[(side + 2) % 4];
            let inner = ((next.0 - b.0) * deep, (next.1 - b.1) * deep);
            let along = |p: (f32, f32)| (p.0 + inner.0, p.1 + inner.1);
            self.shape(at, &[a, b, along(b), along(a)], rgb(rim));
        }
        if tile.terrain == Terrain::Water && tile.dice.is_multiple_of(3) {
            // The light glitters on the water.
            let shine = (diorama::clock() * 1.4 + (tile.dice % 63) as f32 / 10.0).sin();
            if shine > 0.2 {
                let x = (tile.dice >> 9) as f32 % 30.0 - 15.0;
                let sun = diorama::mood(self.region).sun;
                self.glow((at.0 + x, at.1), (26.0 * shine, 5.0), sun << 8 | 0xe0);
            }
        }
    }

    /// What lies on the ground of a cell, painted after all of the ground.
    fn detail(&mut self, cell: Coord, tile: &Tile) {
        let at = center((cell.x as f32, cell.y as f32));
        let ground = match tile.terrain {
            Terrain::Path => Ground::Earth,
            Terrain::Floor | Terrain::Wall => Ground::Boards,
            Terrain::Water => Ground::Water,
            _ => Ground::Grass,
        };
        let blur = self.blur(at);
        let image = scenery::detail(ground, tile.dice / 3 % 5, blur);
        self.sprite(image, (at.0, at.1 + HALF_H), (HALF_W * 2.0, HALF_H * 2.0));
        // Light falls through the leaves here and there.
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

    /// The shadow of what rises from a cell, away from the sun.
    fn shadow(&mut self, cell: Coord, tile: &Tile) {
        let at = center((cell.x as f32, cell.y as f32));
        let dark = diorama::SHADOW;
        match (tile.grows, tile.hall) {
            (_, Some((_, last))) if last == cell => {
                self.glow((at.0 + 70.0, at.1 + 14.0), (330.0, 150.0), dark);
            }
            (Some(Kind::Tuft | Kind::Flowers), _) | (None, _) => {}
            (Some(Kind::Lantern), _) => {
                let warm = 0xffa6_3cb0;
                self.glow((at.0, at.1 + 4.0), (210.0, 105.0), warm);
            }
            (Some(_), _) => self.glow((at.0 + 24.0, at.1 + 9.0), (122.0, 50.0), dark),
        }
    }

    /// What rises from a cell.
    ///
    /// `own` is where the player stands. What would hide them is faint.
    fn scenery(&mut self, cell: Coord, tile: &Tile, own: Option<(f32, f32)>) {
        let at = center((cell.x as f32, cell.y as f32));
        if let Some((first, last)) = tile.hall {
            self.hall(cell, first, last, &tile.colors);
            return;
        }
        if tile.terrain == Terrain::Wall {
            let [light, dark] = tile.colors.wall;
            self.block(at, 26.0, [light, dark, dark]);
            let roof = tile.colors.roof;
            let eaves = mix(roof, 0x140c20, 30);
            self.block(
                (at.0, at.1 - 26.0),
                7.0,
                [eaves, mix(eaves, 0x140c20, 25), roof],
            );
            self.diamond((at.0, at.1 - 33.0), 0.86, gpui::rgba(0xffffff10));
            return;
        }
        let Some(kind) = tile.grows else { return };
        let variant = tile.dice / 7 % scenery::VARIANTS;
        let faint = own.is_some_and(|own| {
            (at.0 - own.0).abs() < 34.0 && (1.0..FIGURE_HEIGHT + 24.0).contains(&(at.1 - own.1))
        });
        let blur = self.blur(at);
        let image = scenery::picture(tile.region, kind, variant, tile.tint, faint, blur);
        let foot = (at.0, at.1 + scenery::FOOT);
        self.sprite(image, foot, (scenery::WIDE, scenery::HIGH));
    }

    /// The part of a hall that stands in front at this cell. Everybody is drawn
    /// from the back to the front, so a hall is painted in upright strips, each
    /// at the time of the nearest cell in it.
    fn hall(&mut self, cell: Coord, first: Coord, last: Coord, colors: &Palette) {
        let size = (last.x - first.x + 1, last.y - first.y + 1);
        let start = center((first.x as f32, first.y as f32));
        let (wide, high, under) = scenery::building_size(size);
        let left = start.0 - size.1 as f32 * HALF_W - scenery::EAVES;
        let foot = (left + wide / 2.0, start.1 - under + high);
        let blur = self.blur(foot);
        let image = scenery::building(self.region, size, colors.wall, colors.roof, blur);
        let x = center((cell.x as f32, cell.y as f32)).0;
        let far = scenery::EAVES + diorama::PAD as f32;
        let mut strips = Vec::new();
        if cell.y == last.y {
            let over = if cell.x == first.x { far } else { 0.0 };
            strips.push((x - HALF_W - over, x));
        }
        if cell.x == last.x {
            let over = if cell.y == first.y { far } else { 0.0 };
            strips.push((x, x + HALF_W + over));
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
            let image = image.clone();
            self.window.with_content_mask(Some(mask), |window| {
                diorama::paint_at(window, image, middle, size);
            });
        }
    }

    fn floor(&mut self, cells: &[(Coord, Tile)]) {
        for (cell, tile) in cells {
            self.ground(*cell, tile);
        }
        for (cell, tile) in cells {
            self.detail(*cell, tile);
        }
        for (cell, tile) in cells {
            self.shadow(*cell, tile);
        }
    }

    /// The light of lanterns, over everything near them.
    fn lamps(&mut self, cells: &[(Coord, Tile)]) {
        for (cell, tile) in cells {
            let at = center((cell.x as f32, cell.y as f32));
            if tile.grows == Some(Kind::Lantern) {
                let flicker = (diorama::clock() * 2.3 + tile.dice as f32 % 7.0).sin() * 6.0;
                self.glow(
                    (at.0, at.1 - 28.0),
                    (118.0 + flicker, 118.0 + flicker),
                    0xffb0_4ad8,
                );
                self.glow((at.0, at.1 - 28.0), (34.0, 34.0), 0xfff0_c0ff);
            }
        }
    }

    fn place(&mut self, cell: Coord, place: &Place, colors: &Palette) {
        let at = center((cell.x as f32, cell.y as f32));
        match place.kind {
            PlaceKind::Person => self.figure(at, Look::of_place(place), 0.0),
            PlaceKind::Encounter { .. } => {
                // A ring, because the floor of the mansion is red as well.
                self.diamond(at, 1.0, rgb(theme::FOE));
                self.diamond(at, 0.84, gpui::rgba(0x3a0c1ec0));
                self.figure(at, Look::of_place(place), 0.0);
            }
            PlaceKind::Landmark => match place.id {
                "shrine_torii" => {
                    let image = scenery::torii(self.region, self.blur(at));
                    self.sprite(image, (at.0, at.1 + 10.0), scenery::TORII);
                }
                "netherworld_tree" => {
                    let trunk = [(-9.0, 4.0), (9.0, 4.0), (4.0, -44.0), (-5.0, -44.0)];
                    self.shape(at, &trunk, rgb(colors.trunk));
                    let crown = [
                        (-30.0, -52.0, 28.0),
                        (28.0, -54.0, 28.0),
                        (0.0, -66.0, 34.0),
                        (-14.0, -84.0, 24.0),
                        (18.0, -82.0, 22.0),
                    ];
                    for (i, (x, y, r)) in crown.into_iter().enumerate() {
                        let color = rgb(colors.leaves[i % 2]);
                        self.oval((at.0 + x, at.1 + y), (r, r * 0.7), color);
                    }
                }
                "shrine_donation_box" => {
                    let image = scenery::donation_box(self.region, self.blur(at));
                    self.sprite(image, (at.0, at.1 + 13.0), scenery::BOX);
                }
                "forest_mushrooms" => {
                    for (x, y, r) in [(-10.0, 2.0, 11.0), (10.0, 4.0, 8.0), (2.0, -6.0, 14.0)] {
                        let stem = [(-3.0, 0.0), (3.0, 0.0), (3.0, -r), (-3.0, -r)];
                        self.shape((at.0 + x, at.1 + y), &stem, rgb(0xe8e0d0));
                        self.oval((at.0 + x, at.1 + y - r), (r, r * 0.55), rgb(0xb06ad0));
                    }
                }
                "village_statue" | "muenzuka_graves" => {
                    self.oval(at, (14.0, 6.0), gpui::rgba(0x00000040));
                    let stone = [
                        (-10.0, 2.0),
                        (10.0, 2.0),
                        (8.0, -26.0),
                        (0.0, -31.0),
                        (-8.0, -26.0),
                    ];
                    self.shape(at, &stone, rgb(0xa9a7ad));
                    self.shape(
                        at,
                        &[(0.0, 2.0), (10.0, 2.0), (8.0, -26.0), (0.0, -31.0)],
                        rgb(0x87858c),
                    );
                }
                // A signpost.
                _ => {
                    self.oval(at, (8.0, 4.0), gpui::rgba(0x00000040));
                    let post = [(-2.0, 0.0), (2.0, 0.0), (2.0, -30.0), (-2.0, -30.0)];
                    self.shape(at, &post, rgb(0x6d4526));
                    let board = [
                        (-14.0, -18.0),
                        (12.0, -18.0),
                        (18.0, -24.0),
                        (12.0, -30.0),
                        (-14.0, -30.0),
                    ];
                    self.shape(at, &board, rgb(0xa97545));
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
    pen.floor(&cells);
    if let Some(cell) = hover {
        pen.diamond(
            center((cell.x as f32, cell.y as f32)),
            0.9,
            gpui::rgba(0xffffff50),
        );
    }
    let depth = |f: &Figure| f.at.0 + f.at.1;
    let own = figures.iter().find(|f| f.own).map(|f| center(f.at));
    let mut figures = figures;
    figures.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
    let mut names = Vec::new();
    let mut waiting = figures.into_iter().peekable();
    let mut draw = |pen: &mut Pen, f: Figure| {
        let at = center(f.at);
        if f.own {
            pen.diamond(at, 0.7, gpui::rgba(theme::GOLD << 8 | 0xc0));
            pen.diamond(at, 0.55, gpui::rgba(0x00000040));
        }
        pen.figure(at, f.look, f.hop);
        if let Some(name) = f.name {
            names.push(((at.0, at.1 - 64.0), name));
        }
    };
    // From the back to the front, so that a tree hides who stands behind it.
    let land = land();
    // Not only near a place, but on its cell.
    let place_on = |cell: Coord| match land.terrain(cell) {
        Terrain::Place => land.place_at(cell),
        _ => None,
    };
    for (cell, tile) in &cells {
        while let Some(f) = waiting.next_if(|f| depth(f) < (cell.x + cell.y) as f32 - 0.5) {
            draw(&mut pen, f);
        }
        pen.scenery(*cell, tile, own);
        if let Some(place) = place_on(*cell) {
            pen.place(*cell, place, &tile.colors);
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
            let at = center((*x as f32, *y as f32));
            pen.diamond((at.0, at.1 - 24.0), 1.03, gpui::rgba(0xc9cbe0 << 8 | mist));
        }
    }
    pen.lamps(&cells);
    diorama::atmosphere(region, bounds, pen.window);
    diorama::motes(region, bounds, pen.window);
    for (cell, place) in cells.iter().filter_map(|(c, _)| Some((c, place_on(*c)?))) {
        let at = center((cell.x as f32, cell.y as f32));
        let (above, color) = match place.kind {
            PlaceKind::Person => (-64.0, theme::TEXT),
            PlaceKind::Encounter { .. } => (-64.0, 0xff9a8a),
            PlaceKind::Landmark if place.id == "netherworld_tree" => (-108.0, 0xc9ced8),
            PlaceKind::Landmark if place.id == "shrine_torii" => (-94.0, 0xc9ced8),
            PlaceKind::Landmark => (-36.0, 0xc9ced8),
        };
        pen.label((at.0, at.1 + above), place.name.into(), color);
    }
    for (at, name) in names {
        pen.label(at, name, 0xa9d4ff);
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
    let (x, y) = center((first.x as f32, first.y as f32));
    let (cx0, cy0) = board.center(0, 0);
    let origin = (
        f32::from(corner.x) + cx0 - x * scale,
        f32::from(corner.y) + cy0 - y * scale,
    );
    let view = View { origin, scale };
    let region = land().zone(middle).id;
    let mut pen = Pen {
        view,
        bounds,
        region,
        window,
        cx,
    };
    let cells: Vec<_> = view.cells(bounds).map(|cell| (cell, tile(cell))).collect();
    pen.floor(&cells);
    for (cell, tile) in &cells {
        let (x, y) = (cell.x - first.x, cell.y - first.y);
        let within = |v: i32, last: i32, more: i32| (-1..last + more).contains(&v);
        // Nothing stands on the board, or so near in front that it hides it.
        if within(x, board.width, 4) && within(y, board.height, 4) {
            continue;
        }
        pen.scenery(*cell, tile, None);
    }
    pen.lamps(&cells);
    diorama::atmosphere(region, bounds, pen.window);
}

/// Paint the texture of the ground on a cell of a battle's board.
pub fn paint_detail(
    window: &mut Window,
    region: &str,
    middle: gpui::Point<Pixels>,
    tile_w: f32,
    variant: u32,
) {
    let ground = match region {
        "scarlet_devil_mansion" => Ground::Boards,
        "netherworld" | "former_hell" => Ground::Earth,
        _ => Ground::Grass,
    };
    let scale = tile_w / (HALF_W * 2.0);
    let pad = diorama::PAD as f32 * 2.0;
    let size = ((HALF_W * 2.0 + pad) * scale, (HALF_H * 2.0 + pad) * scale);
    let image = scenery::detail(ground, variant % 5, 0);
    diorama::paint_at(window, image, (middle.x.into(), middle.y.into()), size);
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_content::SHRINE_CELL;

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
                let (cx, cy) = center((cell.x as f32, cell.y as f32));
                let off = (
                    (f32::from(at.x) - view.origin.0) / view.scale - cx,
                    (f32::from(at.y) - view.origin.1) / view.scale - cy,
                );
                assert!(
                    off.0.abs() / HALF_W + off.1.abs() / HALF_H <= 1.01,
                    "{off:?}"
                );
            }
        }
    }
}
