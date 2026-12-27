//! Paints a zone: the ground, what stands on it, and the people walking there.
//! The land is drawn from flat shapes, so a new zone needs no image files. The
//! people are the figures in `art`.

use gpui::{
    App, Bounds, Corners, Hsla, PathBuilder, Pixels, SharedString, TextRun, Window, point, px, rgb,
};
use hakurei_content::{Place, PlaceKind, Terrain, Zone};
use hakurei_core::world::grid::Coord;

use crate::{art, theme};

/// Size of one cell on the map before scaling (2:1, isometric-view.md).
const HALF_W: f32 = 32.0;
const HALF_H: f32 = 16.0;
/// How deep the slab of earth under a zone is.
const SLAB: f32 = 26.0;
/// How tall somebody stands on it.
const FIGURE_HEIGHT: f32 = 62.0;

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

impl Palette {
    /// The land at dusk, so that the people and the exits stand out from it.
    fn at_dusk(self) -> Self {
        let dim = |color: u32| {
            let mix = |shift: u32| {
                let of = |c: u32| (c >> shift) & 0xff;
                ((of(color) * 72 + of(0x2c2458) * 28) / 100) << shift
            };
            mix(16) | mix(8) | mix(0)
        };
        Self {
            grass: self.grass.map(dim),
            path: dim(self.path),
            floor: dim(self.floor),
            flowers: self.flowers,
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

/// Where the map lies on the screen.
#[derive(Clone, Copy)]
pub struct View {
    origin: (f32, f32),
    scale: f32,
}

impl View {
    /// Fit a zone into `bounds`.
    pub fn fit(zone: &Zone, bounds: Bounds<Pixels>) -> Self {
        let (w, h) = zone.size();
        let (w, h) = (w as f32, h as f32);
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        // Trees and names rise above the northern corner.
        let above = 56.0;
        let rise = above - SLAB;
        let scale = (width / ((w + h) * HALF_W)).min(height / ((w + h) * HALF_H + above + SLAB));
        let center = point(
            px((w - h) / 2.0 * HALF_W),
            px(((w + h) / 2.0 - 1.0) * HALF_H),
        );
        Self {
            origin: (
                f32::from(bounds.origin.x) + width / 2.0 - f32::from(center.x) * scale,
                f32::from(bounds.origin.y) + (height + rise * scale) / 2.0
                    - f32::from(center.y) * scale,
            ),
            scale,
        }
    }

    /// The cell that a player means with a point of the window: the one of the
    /// place drawn there, which may rise above other cells, or the ground.
    pub fn pick(&self, zone: &Zone, at: gpui::Point<Pixels>) -> Coord {
        let x = (f32::from(at.x) - self.origin.0) / self.scale;
        let y = (f32::from(at.y) - self.origin.1) / self.scale;
        zone.places
            .iter()
            .filter(|p| !matches!(p.kind, PlaceKind::Exit { .. }))
            .filter(|p| {
                let (cx, cy) = center((p.pos.0 as f32, p.pos.1 as f32));
                (x - cx).abs() < 16.0 && (-FIGURE_HEIGHT..6.0).contains(&(y - cy))
            })
            // The one in front.
            .max_by_key(|p| p.pos.0 + p.pos.1)
            .map_or_else(|| self.cell(at), Place::cell)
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
        self.window.paint_quad(
            gpui::fill(plate, gpui::rgba(theme::NIGHT << 8 | 0xc8)).corner_radii(px(4.0)),
        );
        let _ = line.paint(point(left, top), size * 1.4, self.window, self.cx);
    }

    /// Somebody with their feet at `at`, lifted off the ground by `hop`.
    fn figure(&mut self, at: (f32, f32), look: Look, hop: f32) {
        self.oval(at, (13.0, 6.0), gpui::rgba(0x00000060));
        let feet = (at.0, at.1 + 3.0 - hop);
        match look {
            Look::Known(name) => {
                let View { origin, scale } = self.view;
                let height = FIGURE_HEIGHT * scale;
                let Some(image) = art::figure(name, height) else {
                    return;
                };
                let width = height * 0.75;
                let corner = point(
                    px(origin.0 + feet.0 * scale - width / 2.0),
                    px(origin.1 + feet.1 * scale - height),
                );
                let bounds = Bounds::new(corner, gpui::size(px(width), px(height)));
                let _ = self
                    .window
                    .paint_image(bounds, Corners::default(), image, 0, false);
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

    /// The sides of the slab of earth the zone stands on.
    fn slab(&mut self, (width, height): (i32, i32), color: u32) {
        let (w, h) = (width as f32 - 0.5, height as f32 - 0.5);
        let (west, south, east) = (center((-0.5, h)), center((w, h)), center((w, -0.5)));
        let mut side = |a: (f32, f32), b: (f32, f32), shade: u32| {
            let wall = [a, b, (b.0, b.1 + SLAB), (a.0, a.1 + SLAB)];
            self.shape((0.0, 0.0), &wall, rgb(color));
            self.shape((0.0, 0.0), &wall, gpui::rgba(shade));
        };
        side(west, south, 0x00000000);
        side(south, east, 0x00000050);
    }

    fn ground(&mut self, cell: Coord, terrain: Terrain, colors: &Palette) {
        let at = center((cell.x as f32, cell.y as f32));
        let shade = ((cell.x * 7 + cell.y * 13) % 3 == 0) as usize;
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

    fn place(&mut self, place: &Place, colors: &Palette) {
        let at = center((place.pos.0 as f32, place.pos.1 as f32));
        match place.kind {
            PlaceKind::Exit { .. } => {
                self.diamond(at, 0.8, gpui::rgba(0xffe9a860));
                self.diamond(at, 0.45, gpui::rgba(0xffe9a8c0));
            }
            PlaceKind::Person => self.figure(at, Look::of_place(place), 0.0),
            PlaceKind::Encounter { .. } => {
                // A ring, because the floor of the mansion is red as well.
                self.diamond(at, 1.0, rgb(theme::FOE));
                self.diamond(at, 0.84, gpui::rgba(0x3a0c1ec0));
                self.figure(at, Look::of_place(place), 0.0);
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

/// Paint the zone with everyone in it. `hover` is the cell a click would walk
/// to.
pub fn paint(
    zone: &Zone,
    view: View,
    figures: Vec<Figure>,
    hover: Option<Coord>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut pen = Pen { view, window, cx };
    let colors = palette(zone.id).at_dusk();
    let (width, height) = zone.size();
    let cells = || {
        (0..width + height - 1).flat_map(move |sum| {
            (0..width)
                .map(move |x| Coord::new(x, sum - x))
                .filter(move |c| c.y >= 0 && c.y < height)
        })
    };
    pen.slab((width, height), theme::ground(zone.id).side);
    for cell in cells() {
        if let Some(mut terrain) = zone.terrain(cell) {
            // Somebody inside a building stands on its floor.
            let beside = zone.terrain(Coord::new(cell.x, cell.y + 1));
            if terrain == Terrain::Place && beside == Some(Terrain::Floor) {
                terrain = Terrain::Floor;
            }
            pen.ground(cell, terrain, &colors);
        }
    }
    if let Some(cell) = hover {
        pen.diamond(
            center((cell.x as f32, cell.y as f32)),
            0.9,
            gpui::rgba(0xffffff50),
        );
    }
    let depth = |f: &Figure| f.at.0 + f.at.1;
    let own = figures.iter().find(|f| f.own).map(|f| f.at);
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
    for cell in cells() {
        while let Some(f) = waiting.next_if(|f| depth(f) < (cell.x + cell.y) as f32 - 0.5) {
            draw(&mut pen, f);
        }
        if let Some(terrain) = zone.terrain(cell) {
            pen.scenery(cell, terrain, &colors);
        }
        if let Some(place) = zone.places.iter().find(|p| p.cell() == cell) {
            pen.place(place, &colors);
        }
    }
    for f in waiting {
        draw(&mut pen, f);
    }
    // Standing on an exit, the player is in front of its name.
    let on_exit = |place: &&Place| {
        matches!(place.kind, PlaceKind::Exit { .. })
            && own.is_some_and(|(x, y)| {
                (x - place.pos.0 as f32).abs() + (y - place.pos.1 as f32).abs() < 1.5
            })
    };
    for place in zone.places.iter().filter(|place| !on_exit(place)) {
        let at = center((place.pos.0 as f32, place.pos.1 as f32));
        let (above, color) = match place.kind {
            PlaceKind::Exit { .. } => (-14.0, 0xffe9a8),
            PlaceKind::Person => (-64.0, theme::TEXT),
            PlaceKind::Encounter { .. } => (-64.0, 0xff9a8a),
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
    use hakurei_content::ZONES;

    #[test]
    fn a_click_finds_the_cell_that_was_drawn_there() {
        for (width, height) in [(1280.0, 720.0), (640.0, 900.0)] {
            let origin = point(px(12.0), px(30.0));
            let bounds = Bounds::new(origin, gpui::size(px(width), px(height)));
            for zone in ZONES {
                let view = View::fit(zone, bounds);
                let (w, h) = zone.size();
                for cell in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1), (5, 7)] {
                    let (x, y) = center((cell.0 as f32, cell.1 as f32));
                    let at = point(
                        px(view.origin.0 + (x + 9.0) * view.scale),
                        px(view.origin.1 + (y - 5.0) * view.scale),
                    );
                    assert!(bounds.contains(&at), "{} {cell:?} is off screen", zone.id);
                    assert_eq!(view.cell(at), Coord::new(cell.0, cell.1));
                }
            }
        }
    }
}
