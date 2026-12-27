//! Paints the part of the land around the player: the ground, what stands on it,
//! and the people walking there. Everything is drawn from flat shapes, so a new
//! zone needs no image files.

use gpui::{App, Bounds, Hsla, PathBuilder, Pixels, SharedString, TextRun, Window, point, px, rgb};
use hakurei_content::{Place, PlaceKind, Terrain, ZONES, land};
use hakurei_core::world::grid::Coord;

/// Size of one cell on the map before scaling (2:1, isometric-view.md).
const HALF_W: f32 = 32.0;
const HALF_H: f32 = 16.0;

/// The colours of a zone.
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
pub struct Look {
    robe: u32,
    hair: u32,
    hat: Option<u32>,
}

impl Look {
    const fn new(robe: u32, hair: u32) -> Self {
        Self {
            robe,
            hair,
            hat: None,
        }
    }

    const fn hat(self, hat: u32) -> Self {
        Self {
            hat: Some(hat),
            ..self
        }
    }

    /// The character the player chose.
    pub fn of_class(class: u32) -> Self {
        match class {
            hakurei_core::world::MARISA => MARISA,
            _ => REIMU,
        }
    }

    /// Another player. The same name always looks the same.
    pub fn of_player(subject: &str) -> Self {
        const ROBES: [u32; 6] = [0x6f8fd6, 0x7bb274, 0xc98bd0, 0xd9a14e, 0x5fb3b3, 0xb0b4c4];
        let hash = subject
            .bytes()
            .fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
        Self::new(ROBES[hash % ROBES.len()], 0x4a3a35)
    }

    fn of_place(place: &Place) -> Self {
        match place.id {
            "shrine_reimu" => REIMU,
            "forest_marisa" => MARISA,
            "forest_alice" => Self::new(0x4f73c4, 0xf0d683),
            "village_school" => Self::new(0x2f4f9e, 0xb9c6e4).hat(0x2f4f9e),
            "village_archive" => Self::new(0x6fae5a, 0x6d3f8c),
            "mansion_hall" => Self::new(0xf1c3cb, 0x9db4e8).hat(0xf1c3cb),
            "mansion_library" => Self::new(0xc79be0, 0x7a4fa8).hat(0xd9bce8),
            "mansion_gate" => Self::new(0x3f8f5a, 0xc43c2c).hat(0x3f8f5a),
            "mountain_moriya" => Self::new(0x4c8fd0, 0x5fbf6a),
            "mountain_aya" => Self::new(0xeeeeee, 0x2a2a30).hat(0xc4302b),
            "mountain_nitori" => Self::new(0x3f86c9, 0x63b7dd).hat(0x4a9a55),
            "bamboo_guide" => Self::new(0xc4302b, 0xece9e4),
            "bamboo_thicket" => Self::new(0xf1c3cb, 0x9db4e8).hat(0xf1c3cb),
            "netherworld_steps" => Self::new(0x3f7f63, 0xe8ebef),
            "hell_yuugi" => Self::new(0xeeeeee, 0xf0d060),
            "hell_satori" => Self::new(0x7fb6d9, 0xd58bb4),
            "muenzuka_ferry" => Self::new(0x3f63a8, 0xc9443a),
            // The ice fairies of the lake and the forest.
            _ => Self::new(0x3f7fd0, 0x9fdcf5),
        }
    }
}

const REIMU: Look = Look::new(0xd0352f, 0x3a2a28).hat(0xe04038);
const MARISA: Look = Look::new(0x26262e, 0xf2cf5b).hat(0x26262e);

/// Somebody on the map, at a position between cells while they walk.
pub struct Figure {
    pub at: (f32, f32),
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
                (x - cx).abs() < 13.0 && (-50.0..6.0).contains(&(y - cy))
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
    let colors = palette(land().zone(cell).id);
    match land().terrain(cell) {
        Terrain::Path | Terrain::Floor | Terrain::Place => colors.path,
        Terrain::Tree | Terrain::Bamboo => colors.leaves[0],
        Terrain::Rock => colors.rock[1],
        Terrain::Water => colors.water[0],
        Terrain::Wall => colors.roof,
        Terrain::Grass | Terrain::Flowers => colors.grass[0],
    }
}

struct Pen<'a> {
    view: View,
    window: &'a mut Window,
    cx: &'a mut App,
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
        self.window
            .paint_quad(gpui::fill(plate, gpui::rgba(0x14121ab8)).corner_radii(px(4.0)));
        let _ = line.paint(point(left, top), size * 1.4, self.window, self.cx);
    }

    fn figure(&mut self, at: (f32, f32), look: Look) {
        let Look { robe, hair, hat } = look;
        self.oval(at, (11.0, 5.0), gpui::rgba(0x00000050));
        self.shape(
            at,
            &[(-4.0, -25.0), (4.0, -25.0), (10.0, -1.0), (-10.0, -1.0)],
            rgb(robe),
        );
        self.oval((at.0, at.1 - 31.0), (8.5, 9.0), rgb(hair));
        self.oval((at.0, at.1 - 29.5), (5.5, 6.0), rgb(0xf6ddc8));
        if let Some(hat) = hat {
            let brim = [
                (-11.0, -36.0),
                (11.0, -36.0),
                (5.0, -39.0),
                (0.0, -49.0),
                (-5.0, -39.0),
            ];
            self.shape(at, &brim, rgb(hat));
        }
    }

    fn ground(&mut self, cell: Coord, terrain: Terrain, colors: &Palette) {
        let at = center((cell.x as f32, cell.y as f32));
        let shade = ((cell.x * 7 + cell.y * 13).rem_euclid(3) == 0) as usize;
        let color = match terrain {
            Terrain::Path => colors.path,
            Terrain::Floor | Terrain::Wall => colors.floor,
            Terrain::Water => colors.water[0],
            Terrain::Rock => colors.rock[1],
            _ => colors.grass[shade],
        };
        // A little larger than the cell, so that no seams show.
        self.diamond(at, 1.03, rgb(color));
        match terrain {
            Terrain::Water if shade == 0 => {
                let ripple = [(-12.0, 0.0), (0.0, -2.0), (12.0, 0.0), (0.0, 2.0)];
                self.shape(at, &ripple, rgb(colors.water[1]));
            }
            Terrain::Flowers => {
                for (x, y) in [(-10.0, 0.0), (1.0, -7.0), (10.0, 1.0), (-1.0, 6.0)] {
                    self.oval((at.0 + x, at.1 + y), (2.6, 2.2), rgb(colors.flowers));
                }
            }
            _ => {}
        }
    }

    /// What rises from a cell.
    fn scenery(&mut self, cell: Coord, terrain: Terrain, colors: &Palette) {
        let at = center((cell.x as f32, cell.y as f32));
        // The same cell always looks the same.
        let vary = ((cell.x * 31 + cell.y * 17).rem_euclid(7)) as f32;
        match terrain {
            Terrain::Tree => {
                let top = -44.0 - vary * 2.0;
                self.oval(at, (15.0, 7.0), gpui::rgba(0x00000040));
                let trunk = [(-3.0, 0.0), (3.0, 0.0), (3.0, -14.0), (-3.0, -14.0)];
                self.shape(at, &trunk, rgb(colors.trunk));
                self.oval((at.0, at.1 - 24.0), (19.0, 14.0), rgb(colors.leaves[0]));
                self.oval(
                    (at.0 - 3.0, at.1 + top + 12.0),
                    (13.0, 11.0),
                    rgb(colors.leaves[1]),
                );
            }
            Terrain::Bamboo => {
                for (i, x) in [-14.0, -4.0, 6.0, 15.0].into_iter().enumerate() {
                    let foot = at.1 + [2.0, -5.0, 6.0, 0.0][i];
                    let height = 48.0 + ((vary as usize + i * 3) % 5) as f32 * 5.0;
                    let stalk = [(-1.6, 0.0), (1.6, 0.0), (1.6, -height), (-1.6, -height)];
                    let foot = (at.0 + x, foot);
                    self.shape(foot, &stalk, rgb(colors.leaves[i % 2]));
                    let leaf = [(0.0, -height), (11.0, 5.0 - height), (0.0, 7.0 - height)];
                    self.shape(foot, &leaf, rgb(colors.leaves[1]));
                }
            }
            Terrain::Rock => {
                let up = 16.0 + vary * 3.0;
                let (w, h) = (HALF_W, HALF_H);
                let [light, dark, _] = colors.rock;
                self.shape(at, &[(-w, 0.0), (0.0, h), (2.0, -up)], rgb(light));
                self.shape(at, &[(0.0, h), (w, 0.0), (2.0, -up)], rgb(dark));
                self.shape(at, &[(-w, 0.0), (2.0, -up), (0.0, -h)], rgb(colors.rock[2]));
            }
            Terrain::Wall => {
                let [light, dark] = colors.wall;
                self.block(at, 26.0, [light, dark, dark]);
                self.block((at.0, at.1 - 26.0), 7.0, [colors.roof; 3]);
                self.diamond((at.0, at.1 - 33.0), 0.86, gpui::rgba(0xffffff18));
            }
            _ => {}
        }
    }

    fn place(&mut self, cell: Coord, place: &Place, colors: &Palette) {
        let at = center((cell.x as f32, cell.y as f32));
        match place.kind {
            PlaceKind::Person => self.figure(at, Look::of_place(place)),
            PlaceKind::Encounter { .. } => {
                self.diamond(at, 1.0, gpui::rgba(0xd8303080));
                self.figure(at, Look::of_place(place));
            }
            PlaceKind::Landmark => match place.id {
                "shrine_torii" => {
                    let red = rgb(0xc4302b);
                    for x in [-22.0, 18.0] {
                        let post = [(x, 4.0), (x + 5.0, 4.0), (x + 5.0, -52.0), (x, -52.0)];
                        self.shape(at, &post, red);
                    }
                    let beam = [(-27.0, -40.0), (28.0, -40.0), (28.0, -44.0), (-27.0, -44.0)];
                    self.shape(at, &beam, red);
                    let top = [(-32.0, -52.0), (33.0, -52.0), (37.0, -61.0), (-36.0, -61.0)];
                    self.shape(at, &top, rgb(0x2b2426));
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
                    self.block(at, 14.0, [0x8a5a34, 0x6d4526, 0xa97545]);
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
    let mut pen = Pen { view, window, cx };
    let land = land();
    let cells: Vec<(Coord, Terrain, Palette)> = view
        .cells(bounds)
        .map(|cell| (cell, land.terrain(cell), palette(land.zone(cell).id)))
        .collect();
    for (cell, terrain, colors) in &cells {
        let mut terrain = *terrain;
        // Somebody inside a building stands on its floor.
        let beside = land.terrain(Coord::new(cell.x, cell.y + 1));
        if terrain == Terrain::Place && beside == Terrain::Floor {
            terrain = Terrain::Floor;
        }
        pen.ground(*cell, terrain, colors);
    }
    if let Some(cell) = hover {
        pen.diamond(
            center((cell.x as f32, cell.y as f32)),
            0.9,
            gpui::rgba(0xffffff50),
        );
    }
    let depth = |f: &Figure| f.at.0 + f.at.1;
    let mut figures = figures;
    figures.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
    let mut names = Vec::new();
    let mut waiting = figures.into_iter().peekable();
    let mut draw = |pen: &mut Pen, f: Figure| {
        let at = center(f.at);
        if f.own {
            pen.diamond(at, 0.7, gpui::rgba(0xffd479b0));
            pen.diamond(at, 0.55, gpui::rgba(0x00000040));
        }
        pen.figure(at, f.look);
        if let Some(name) = f.name {
            names.push(((at.0, at.1 - 54.0), name));
        }
    };
    // From the back to the front, so that a tree hides who stands behind it.
    for (cell, terrain, colors) in &cells {
        while let Some(f) = waiting.next_if(|f| depth(f) < (cell.x + cell.y) as f32 - 0.5) {
            draw(&mut pen, f);
        }
        pen.scenery(*cell, *terrain, colors);
        if *terrain == Terrain::Place
            && let Some(place) = land.place_at(*cell)
        {
            pen.place(*cell, place, colors);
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
    let shown = cells
        .iter()
        .filter(|(_, terrain, _)| *terrain == Terrain::Place);
    for (cell, place) in shown.filter_map(|(cell, ..)| Some((cell, land.place_at(*cell)?))) {
        let at = center((cell.x as f32, cell.y as f32));
        let (above, color) = match place.kind {
            PlaceKind::Person => (-54.0, 0xf0f0f0),
            PlaceKind::Encounter { .. } => (-54.0, 0xff9a8a),
            PlaceKind::Landmark if place.id == "netherworld_tree" => (-108.0, 0xc9ced8),
            PlaceKind::Landmark if place.id == "shrine_torii" => (-68.0, 0xc9ced8),
            PlaceKind::Landmark => (-36.0, 0xc9ced8),
        };
        pen.label((at.0, at.1 + above), place.name.into(), color);
    }
    for (at, name) in names {
        pen.label(at, name, 0xa9d4ff);
    }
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
