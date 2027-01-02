//! The world screen: the player walks through Gensokyo, meets who else is
//! around, and challenges the encounters. The land scrolls with them.
//!
//! The server decides where everybody stands. The client walks ahead of the
//! answer, because it knows the same land, and corrects itself if the server
//! disagrees.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, RenderImage, SharedString, StatefulInteractiveElement,
    Styled, div, px, rgb, rgba,
};
use hakurei_client::world::{Location, Occupant};
use hakurei_content::{
    DONATION_BOX, FEAST_PLACE, Place, PlaceKind, SHRINE_CELL, Zone, land, zones,
};
use hakurei_core::world::grid::{Coord, chebyshev};
use tokio::sync::mpsc;

use crate::errands::{ErrandBoard, Offer};
use crate::people::{Facing, Pose};
use crate::player_menu::Picked;
use crate::social_link::SocialCommand;
use crate::story_view::{StoryAction, StoryView};
use crate::theme::Mark;
use crate::world_link::{WorldCommand, WorldUpdate};
use crate::zone_art::{self, Figure, Look, View};
use crate::{art, theme};

/// How long one step takes.
const STEP: Duration = Duration::from_millis(140);
/// How many offerings the player gives at once.
const GIFT: u32 = 10;

/// The server hears about a long walk in parts of this many steps, so that
/// others see the player pass and the player sees who is on the way.
const PART: usize = 12;
/// How many steps before the end of a part the next one is sent.
const AHEAD: usize = 6;
/// Most steps of a walk. Every place in Gensokyo is nearer.
const FARTHEST: u32 = 600;
/// Somebody who moved farther than this between two looks is not shown walking.
const STRIDE: u32 = 40;
/// How far away players see each other, as the server has it.
const SIGHT: u32 = 24;
/// How long the name of a region shows when the player enters it.
const BANNER_FOR: Duration = Duration::from_millis(2600);
/// Room under the place panel for the menu bar.
const PLACE_ABOVE: f32 = 88.0;
/// How long a notice stays.
const NOTICE_FOR: Duration = Duration::from_secs(5);

/// Somebody who stands on a cell or walks along a path.
struct Walker {
    /// From where they were to where they are going.
    path: Vec<Coord>,
    since: Instant,
    /// Where they looked before this path.
    before: Facing,
}

impl Walker {
    fn at(cell: Coord, now: Instant) -> Self {
        Self {
            path: vec![cell],
            since: now,
            before: Facing::DownRight,
        }
    }

    /// Suddenly somewhere else, still looking the same way.
    fn put(&mut self, cell: Coord, now: Instant) {
        let before = self.pose(now).facing;
        *self = Self {
            before,
            ..Self::at(cell, now)
        };
    }

    /// The step they are on, and how much of it is done.
    fn step(&self, now: Instant) -> (usize, f32) {
        let steps = now.duration_since(self.since).as_secs_f32() / STEP.as_secs_f32();
        let last = self.path.len() - 1;
        if steps >= last as f32 {
            (last, 0.0)
        } else {
            (steps as usize, steps.fract())
        }
    }

    fn walking(&self, now: Instant) -> bool {
        self.step(now).0 + 1 < self.path.len()
    }

    /// They look where they walk, and after it where they came to a stop.
    fn pose(&self, now: Instant) -> Pose {
        let (i, done) = self.step(now);
        let i = i.min(self.path.len().saturating_sub(2));
        let facing = match self.path[i..] {
            [from, to, ..] => Facing::towards((from.x, from.y), (to.x, to.y)),
            _ => None,
        };
        let facing = facing.unwrap_or(self.before);
        if self.walking(now) {
            Pose::walking(facing, i as f32 + done)
        } else {
            Pose::standing(facing)
        }
    }

    fn position(&self, now: Instant) -> (f32, f32) {
        let (i, done) = self.step(now);
        let from = self.path[i];
        let to = self.path.get(i + 1).copied().unwrap_or(from);
        let between = |a: i32, b: i32| a as f32 + (b - a) as f32 * done;
        (between(from.x, to.x), between(from.y, to.y))
    }

    /// The cell a new path has to start from: they finish the step they are on.
    fn next_cell(&self, now: Instant) -> Coord {
        let next = self.step(now).0 + 1;
        *self.path.get(next).unwrap_or(&self.path[next - 1])
    }

    fn goal(&self) -> Coord {
        self.path[self.path.len() - 1]
    }

    /// Continue along `route`, which starts after `next_cell`.
    fn walk(&mut self, route: Vec<Coord>, now: Instant) {
        self.before = self.pose(now).facing;
        let (i, done) = self.step(now);
        let mut path = vec![self.path[i]];
        path.extend(self.path.get(i + 1));
        path.extend(route);
        self.path = path;
        self.since = now - STEP.mul_f32(done);
    }
}

/// Where a click on `cell` leads: there, or next to what stands on it.
fn route(from: Coord, cell: Coord) -> Option<Vec<Coord>> {
    if land().walkable(cell) {
        return land().path(from, cell, FARTHEST);
    }
    // Only a place can be walked up to, not a tree.
    zone_art::places().find(|(at, _)| *at == cell)?;
    route_beside(from, cell)
}

/// The way to the nearest cell next to `cell`.
fn route_beside(from: Coord, cell: Coord) -> Option<Vec<Coord>> {
    (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| Coord::new(cell.x + dx, cell.y + dy)))
        .filter(|beside| *beside != cell)
        .filter_map(|beside| land().path(from, beside, FARTHEST))
        // In front of the place rather than behind it, if both are as near.
        .min_by_key(|path| (path.len(), path.last().map(|c| -(c.x + c.y))))
}

/// The open cell nearest to one the player pointed at on the map of Gensokyo.
fn open_ground_near(cell: Coord) -> Option<Coord> {
    (0..12).find_map(|far: i32| {
        (-far..=far)
            .flat_map(|dx| (-far..=far).map(move |dy| (dx, dy)))
            .filter(|(dx, dy)| dx.abs().max(dy.abs()) == far)
            .map(|(dx, dy)| Coord::new(cell.x + dx, cell.y + dy))
            .find(|cell| land().walkable(*cell))
    })
}

/// The map of Gensokyo, turned like the land on the screen.
mod atlas {
    use super::*;

    /// Width in the corner and in the window. It is half as high.
    pub const SMALL: f32 = 280.0;
    pub const LARGE: f32 = 820.0;
    /// Pixels for each cell along a side.
    const FINE: u32 = 2;

    fn side() -> f32 {
        let (width, height) = land().size();
        (width + height) as f32
    }

    /// Where a position in the land lies on a map of this width.
    pub fn spot((x, y): (f32, f32), wide: f32) -> (f32, f32) {
        let height = land().size().1 as f32;
        (
            (x - y + height) / side() * wide,
            (x + y) / side() * wide / 2.0,
        )
    }

    /// The cell under a point of a map of this width.
    pub fn cell((left, top): (f32, f32), wide: f32) -> Coord {
        let across = left / wide * side() - land().size().1 as f32;
        let down = top / wide * 2.0 * side();
        Coord::new(
            ((down + across) / 2.0).floor() as i32,
            ((down - across) / 2.0).floor() as i32,
        )
    }

    pub fn draw() -> Arc<RenderImage> {
        let (width, height) = land().size();
        let (wide, high) = (side() as u32 * FINE, side() as u32 * FINE / 2);
        let image = image::RgbaImage::from_fn(wide, high, |left, top| {
            let cell = cell((left as f32 + 0.5, top as f32 + 0.5), wide as f32);
            if !(0..width).contains(&cell.x) || !(0..height).contains(&cell.y) {
                return image::Rgba([0; 4]);
            }
            let [_, r, g, b] =
                crate::diorama::in_this_light(zone_art::map_color(cell), 0xffe4bc).to_be_bytes();
            // gpui wants blue first.
            image::Rgba([b, g, r, 255])
        });
        Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
    }
}

pub struct ZoneMap {
    /// Whether the server has said where the player is.
    arrived: bool,
    me: Walker,
    /// How much of `me.path` the server has been told: up to this index.
    told: usize,
    look: Look,
    /// By player number.
    others: HashMap<u64, (SharedString, Walker)>,
    /// Walks the server has not answered. Until it has, a regular look at the
    /// world may still show the position before them.
    unanswered: u32,
    /// The region the player is in, and since when.
    region: Option<(&'static Zone, Instant)>,
    hover: Option<Coord>,
    notice: Option<(String, Instant)>,
    /// The cell where the story continues.
    goal: Option<Coord>,
    offline: bool,
    /// Whether the server lets anybody walk.
    pub walking_on: bool,
    /// Where the player goes on to when the connection is back.
    heading: Option<Coord>,
    /// Where the land was last painted.
    view: Rc<Cell<Option<View>>>,
    atlas: Arc<RenderImage>,
    /// Tells what the player can do in the story at the place where they stand.
    pub story: Option<Entity<StoryView>>,
    commands: mpsc::UnboundedSender<WorldCommand>,
    challenge: mpsc::UnboundedSender<&'static Place>,
    /// Other players the player clicks.
    picked: mpsc::UnboundedSender<Picked>,
    /// The donation box.
    social: mpsc::UnboundedSender<SocialCommand>,
    pub donations_on: bool,
    /// Whether the feast after the incident waits for the player.
    pub feast_on: bool,
    pub errands: ErrandBoard,
}

impl ZoneMap {
    pub fn new(
        commands: mpsc::UnboundedSender<WorldCommand>,
        challenge: mpsc::UnboundedSender<&'static Place>,
        picked: mpsc::UnboundedSender<Picked>,
        social: mpsc::UnboundedSender<SocialCommand>,
    ) -> Self {
        Self {
            arrived: false,
            me: Walker::at(SHRINE_CELL, Instant::now()),
            told: 0,
            look: Look::of_class(hakurei_core::world::REIMU),
            others: HashMap::new(),
            unanswered: 0,
            region: None,
            hover: None,
            notice: None,
            goal: None,
            offline: false,
            walking_on: true,
            heading: None,
            view: Rc::default(),
            atlas: atlas::draw(),
            story: None,
            commands,
            challenge,
            picked,
            social,
            donations_on: true,
            feast_on: false,
            errands: ErrandBoard::default(),
        }
    }

    pub fn set_character(&mut self, class: u32) {
        self.look = Look::of_class(class);
    }

    /// Tell the player something.
    pub fn notify(&mut self, text: String) {
        self.notice = Some((text, Instant::now()));
    }

    /// The scenario of the encounter the player stands at.
    pub fn encounter(&self) -> Option<&'static str> {
        match land().place_at(self.me.goal())?.kind {
            PlaceKind::Encounter { scenario } => Some(scenario),
            _ => None,
        }
    }

    pub fn apply(&mut self, update: WorldUpdate) {
        let now = Instant::now();
        match update {
            WorldUpdate::Arrived(there) => {
                self.unanswered = self.unanswered.saturating_sub(1);
                self.hear(there, now);
            }
            WorldUpdate::Here(here) => self.hear(here, now),
            WorldUpdate::Others(others) => self.meet(others, now),
            WorldUpdate::Sheet(_) | WorldUpdate::Off(_) | WorldUpdate::Content(_) => {}
            WorldUpdate::Refused(why) => {
                self.unanswered = self.unanswered.saturating_sub(1);
                self.notice = Some((why, now));
            }
            WorldUpdate::Unanswered => self.unanswered = self.unanswered.saturating_sub(1),
            WorldUpdate::Offline(why) => {
                if !self.offline && self.me.walking(now) {
                    // Nobody saves the steps they take now.
                    self.heading = Some(self.me.goal());
                    self.me.put(self.me.next_cell(now), now);
                    self.told = 0;
                }
                self.offline = true;
                self.notice = Some((why, now));
            }
        }
    }

    /// The server is there and says where the player is.
    fn hear(&mut self, there: Location, now: Instant) {
        if self.offline {
            self.offline = false;
            self.notice = None;
        }
        if self.unanswered > 0 {
            return;
        }
        let fighting = there.battle_id.is_some();
        self.settle(there, now);
        if let Some(goal) = self.heading.take().filter(|_| !fighting) {
            self.walk_to(goal);
        }
    }

    /// Put the player where the server says.
    fn settle(&mut self, there: Location, now: Instant) {
        let cell = there.cell.unwrap_or_default();
        let cell = Coord::new(cell.x, cell.y);
        if self.arrived && self.me.path[self.told] == cell {
            return;
        }
        // Somebody whose walk was cut off has not lost a battle.
        if self.arrived && cell == SHRINE_CELL && self.heading.is_none() {
            self.notice = Some(("You wake up at the shrine.".into(), now));
        }
        self.arrived = true;
        self.me.put(cell, now);
        self.told = 0;
        self.hover = None;
    }

    fn meet(&mut self, others: Vec<Occupant>, now: Instant) {
        let mut before = std::mem::take(&mut self.others);
        for other in others {
            let Some(player) = other.player else {
                continue;
            };
            let cell = other.cell.unwrap_or_default();
            let cell = Coord::new(cell.x, cell.y);
            let walker = match before.remove(&player.number) {
                Some((_, mut walker)) => {
                    if walker.goal() != cell {
                        match land().path(walker.next_cell(now), cell, STRIDE) {
                            Some(route) => walker.walk(route, now),
                            None => walker.put(cell, now),
                        }
                    }
                    walker
                }
                None => Walker::at(cell, now),
            };
            self.others
                .insert(player.number, (player.name.into(), walker));
        }
    }

    /// Walk to a cell, or up to the place that covers it.
    fn walk_to(&mut self, cell: Coord) {
        self.set_out(cell, route);
    }

    /// Walk up to another player.
    pub fn walk_up_to(&mut self, cell: Coord) {
        self.set_out(cell, route_beside);
    }

    fn set_out(&mut self, cell: Coord, route: fn(Coord, Coord) -> Option<Vec<Coord>>) {
        let now = Instant::now();
        if !self.arrived {
            return;
        }
        if !self.walking_on {
            self.notify("Nobody can walk for now.".into());
            return;
        }
        if self.offline {
            self.heading = Some(cell);
            return;
        }
        let Some(route) = route(self.me.next_cell(now), cell) else {
            return;
        };
        self.me.walk(route, now);
        self.told = 0;
        self.hover = None;
        self.tell(now);
    }

    /// Tell the server about the next part of the walk when it is time.
    fn tell(&mut self, now: Instant) {
        let last = self.me.path.len() - 1;
        while self.told < last && self.me.step(now).0 + AHEAD >= self.told {
            self.told = (self.told + PART).min(last);
            self.unanswered += 1;
            let _ = self
                .commands
                .send(WorldCommand::Walk(self.me.path[self.told]));
        }
    }

    fn cell_under(&self, position: Point<Pixels>) -> Option<Coord> {
        Some(self.view.get()?.pick(position))
    }

    /// The other player drawn at a point of the window, the one in front if
    /// there are several.
    fn player_under(&self, position: Point<Pixels>) -> Option<Picked> {
        let (view, now) = (self.view.get()?, Instant::now());
        let depth = |walker: &Walker| {
            let (x, y) = walker.position(now);
            x + y
        };
        let under = self
            .others
            .iter()
            .filter(|(_, (_, walker))| view.covers(walker.position(now), position));
        let (number, (name, walker)) =
            under.max_by(|(_, (_, a)), (_, (_, b))| depth(a).total_cmp(&depth(b)))?;
        Some(Picked {
            number: *number,
            name: name.clone(),
            cell: Some(walker.goal()),
            here: true,
            at: position,
        })
    }

    /// Whether the player is near enough to join somebody's battle there.
    pub fn sees(&self, cell: Coord) -> bool {
        self.arrived && chebyshev(self.me.goal(), cell) <= SIGHT
    }

    /// Mark where the story continues on the map of Gensokyo.
    pub fn set_goal(&mut self, goal: Option<Coord>) {
        self.goal = goal;
    }

    /// The map of Gensokyo, `wide` pixels wide. A click walks there.
    fn map(&self, wide: f32, cx: &mut Context<Self>) -> AnyElement {
        let now = Instant::now();
        let position = self.me.position(now);
        let here = land().zone(self.me.next_cell(now));
        let large = wide > atlas::SMALL;
        // Each kind has a shape of its own, for who can't tell the colours apart.
        let dot = |at: (f32, f32), size: f32, color: u32, mark: Mark| {
            let (x, y) = atlas::spot(at, wide);
            div()
                .absolute()
                .left(px(x - size / 2.0))
                .top(px(y - size / 2.0))
                .child(theme::mark(mark, color, size))
        };
        let others = self.others.values();
        let others =
            others.map(|(_, walker)| dot(walker.position(now), 9.0, theme::ally(), Mark::Square));
        let goal = self.goal.map(|cell| {
            dot(
                (cell.x as f32, cell.y as f32),
                16.0,
                theme::RED,
                Mark::Diamond,
            )
        });
        let marks = self.errands.marks().into_iter();
        let marks = marks.map(|cell| {
            dot(
                (cell.x as f32, cell.y as f32),
                13.0,
                theme::errand(),
                Mark::Triangle,
            )
        });
        // The small map has no room for the names.
        let named = match large && !theme::is_large() {
            true => zones(),
            false => &[],
        };
        let names = named.iter().map(|zone| {
            let (w, h) = zone.size();
            let middle = zone.cell((w / 2, h / 2));
            let (x, y) = atlas::spot((middle.x as f32, middle.y as f32), wide);
            // Where two regions lie close together, their names keep apart.
            let (x, y) = match zone.id {
                "youkai_mountain" => (x + 34.0, y),
                "former_hell" => (x - 14.0, y),
                "bamboo_forest" => (x - 34.0, y + 6.0),
                "human_village" => (x + 8.0, y - 8.0),
                "misty_lake" => (x + 14.0, y - 2.0),
                _ => (x, y),
            };
            const LABEL: f32 = 150.0;
            div()
                .absolute()
                .left(px(x - LABEL / 2.0))
                .top(px(y - 26.0))
                .w(px(LABEL))
                .flex()
                .justify_center()
                .child(
                    theme::control(
                        zone.id,
                        gpui::Role::Button,
                        format!("Walk to {}", zone.name),
                    )
                    .px_1()
                    .bg(rgba(if zone.id == here.id {
                        theme::accent() << 8 | 0xff
                    } else {
                        theme::page() << 8 | 0xe4
                    }))
                    .hover(|s| s.bg(rgb(theme::mist())).text_color(rgb(theme::ink())))
                    .font_family(theme::DISPLAY)
                    .text_size(theme::u(12.0))
                    .line_height(theme::u(18.0))
                    .text_center()
                    .text_color(rgb(if zone.id == here.id {
                        theme::sheet()
                    } else {
                        theme::ink()
                    }))
                    .child(zone.name)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let place = zone.places.first();
                        this.walk_to(zone.cell(place.map_or((w / 2, h / 2), |p| p.pos)));
                        cx.notify();
                    })),
                )
        });
        let at: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let painted = at.clone();
        let picture = self.atlas.clone();
        div()
            .id(if large { "atlas" } else { "small-atlas" })
            .relative()
            .w(px(wide))
            .h(px(wide / 2.0))
            .cursor_pointer()
            .child(
                gpui::canvas(
                    move |bounds, _, _| painted.set(bounds),
                    move |bounds, _, window, _| {
                        let corners = gpui::Corners::default();
                        let _ = window.paint_image(bounds, bounds, corners, picture, 0, false);
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(names)
            .children(others)
            .children(marks)
            .children(goal)
            .child(dot(position, 13.0, theme::GOLD, Mark::Disc))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    let from = event.position - at.get().origin;
                    let cell = atlas::cell((f32::from(from.x), f32::from(from.y)), wide);
                    if let Some(cell) = open_ground_near(cell) {
                        this.walk_to(cell);
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    }

    /// The map in the corner, with the region and who is near.
    pub fn small_map(&self, cx: &mut Context<Self>) -> AnyElement {
        let zone = land().zone(self.me.next_cell(Instant::now()));
        let company = match self.others.len() {
            0 => "nobody near".to_string(),
            1 => "1 player near".to_string(),
            n => format!("{n} players near"),
        };
        theme::quiet()
            .occlude()
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(theme::title(zone.name))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::ally()))
                            .child(company),
                    ),
            )
            // M opens the large one.
            .children((!theme::is_large()).then(|| self.map(atlas::SMALL, cx)))
            .into_any_element()
    }

    /// The map in its window.
    pub fn large_map(&self, cx: &mut Context<Self>) -> AnyElement {
        let zone = land().zone(self.me.next_cell(Instant::now()));
        let key = |color: u32, mark: Mark, text: &'static str| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(theme::mark(mark, color, 14.0))
                .child(theme::words(text))
        };
        let places = zone.places.iter().map(|place| {
            theme::secondary(place.id, place.name)
                .aria_label(format!("Walk to {}", place.name))
                .py_1()
                .text_sm()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.walk_to(zone.cell(place.pos));
                    cx.notify();
                }))
        });
        let places: Vec<_> = places.collect();
        // Large names have no room on the map.
        let regions = zones().iter().filter(|_| theme::is_large()).map(|zone| {
            let place = zone.places.first();
            let (w, h) = zone.size();
            let cell = zone.cell(place.map_or((w / 2, h / 2), |place| place.pos));
            theme::secondary(zone.id, zone.name)
                .aria_label(format!("Walk to {}", zone.name))
                .py_1()
                .text_sm()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.walk_to(cell);
                    cx.notify();
                }))
        });
        let regions: Vec<_> = regions.collect();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.map(atlas::LARGE, cx))
            .child(
                div()
                    .text_sm()
                    .child(theme::title(zone.name).text_color(rgb(theme::accent())))
                    .child(theme::words(zone.about)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .max_w(px(atlas::LARGE))
                    .children(places)
                    .children(regions),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .max_w(px(atlas::LARGE))
                    .gap_4()
                    .text_sm()
                    .text_color(rgb(theme::soft()))
                    .child(key(theme::GOLD, Mark::Disc, "You"))
                    .child(key(theme::RED, Mark::Diamond, "The story goes on here"))
                    .child(key(
                        theme::errand(),
                        Mark::Triangle,
                        "Somebody asks for something",
                    ))
                    .child(key(theme::ally(), Mark::Square, "Other players"))
                    .child(theme::words("Click anywhere to walk there.")),
            )
            .into_any_element()
    }

    /// The name of the region the player has just entered.
    fn banner(&self, now: Instant) -> Option<AnyElement> {
        let (zone, since) = self.region?;
        let shown = now.duration_since(since);
        let left = BANNER_FOR.checked_sub(shown)?.as_secs_f32();
        let opacity = match crate::diorama::is_still() {
            true => 1.0,
            false => (shown.as_secs_f32() * 4.0).min(left * 2.0).min(1.0),
        };
        let leads = zone_art::leader(zone.id).map(|side| {
            div()
                .flex()
                .justify_center()
                .text_color(rgb(theme::accent()))
                .child(format!("{} hold their festival here", side.name))
        });
        Some(
            div()
                .absolute()
                .top(gpui::relative(0.2))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .opacity(opacity)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(theme::upright_sign(theme::kanji(zone.id)))
                        .child(
                            theme::quiet()
                                .px_10()
                                .py_4()
                                .child(
                                    theme::title(zone.name)
                                        .relative()
                                        .text_size(theme::u(40.0))
                                        .line_height(theme::u(48.0)),
                                )
                                .children(leads),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The place the player can use now.
    fn place(&self) -> Option<&'static Place> {
        // Not before the server agrees that the player is there.
        let settled = self.arrived && !self.me.walking(Instant::now()) && self.unanswered == 0;
        land().place_at(self.me.goal()).filter(|_| settled)
    }

    /// What the story wants the player to do at the place where they stand.
    fn story_action(&self, cx: &App) -> Option<StoryAction> {
        self.story.as_ref()?.read(cx).action()
    }

    fn takes_offerings(&self, place: &Place) -> bool {
        self.donations_on && place.id == DONATION_BOX
    }

    fn has_feast(&self, place: &Place) -> bool {
        self.feast_on && place.id == FEAST_PLACE
    }

    /// What somebody at the place asks of the player, if they can do it now.
    fn errand_here(&self, place: &Place) -> Option<&'static str> {
        let offer = self.errands.offer(place)?;
        offer.action.is_ok().then_some(offer.errand.id)
    }

    fn do_errand(&mut self) {
        if let Some(errand) = self.place().and_then(|place| self.errand_here(place)) {
            let _ = self.social.send(SocialCommand::DoErrand(errand));
        }
    }

    /// The list of today's errands. A click walks to where one goes on.
    pub fn errand_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entries = self.errands.entries();
        if entries.is_empty() {
            return None;
        }
        let lines = entries.into_iter().enumerate().map(|(i, entry)| {
            let place = entry.place;
            let line = match entry.done {
                true => div().id(("errand", i)).p(px(3.0)),
                false => theme::row(("errand", i), format!("Walk there: {}", entry.text)),
            };
            let line = line
                .flex()
                .gap_2()
                .text_sm()
                .child(if entry.done { "✓" } else { "・" })
                .child(div().flex_1().min_w_0().child(entry.text));
            if entry.done {
                return line.text_color(rgb(theme::soft()));
            }
            line.on_click(cx.listener(move |this, _, _, cx| {
                if let Some((zone, place)) = hakurei_content::find_place(place) {
                    this.walk_to(zone.cell(place.pos));
                    cx.notify();
                }
            }))
        });
        Some(
            theme::note_of(theme::errand())
                .occlude()
                .px_3()
                .py_2()
                .child(theme::title("Errands today").text_color(rgb(theme::accent())))
                .children(lines)
                .into_any_element(),
        )
    }

    /// Do what the place where the player stands is for: the story first.
    pub fn act(&mut self, cx: &mut Context<Self>) {
        let Some(place) = self.place() else { return };
        match (self.story_action(cx), place.kind) {
            (Some(StoryAction::Talk), _) => {
                if let Some(story) = &self.story {
                    story.update(cx, |story, cx| story.open_talk(cx));
                }
            }
            (Some(StoryAction::Duel), _) | (None, PlaceKind::Encounter { .. }) => {
                let _ = self.challenge.send(place);
            }
            (None, _) if self.errand_here(place).is_some() => self.do_errand(),
            (None, _) if self.has_feast(place) => {
                let _ = self.social.send(SocialCommand::Feast);
            }
            (None, _) if self.takes_offerings(place) => {
                let _ = self.social.send(SocialCommand::Donate(GIFT));
            }
            _ => {}
        }
        cx.notify();
    }

    /// Draw the map again, because the light has changed.
    pub fn relight(&mut self) {
        self.atlas = atlas::draw();
    }

    /// What the arrow keys do: a step along one side of the cells.
    pub fn step(&mut self, (x, y): (i32, i32), cx: &mut Context<Self>) {
        let from = self.me.goal();
        self.walk_to(Coord::new(from.x + x, from.y + y));
        cx.notify();
    }

    /// The nearest place of the region, and the arrow keys that lead there.
    fn nearest(&self) -> Option<(&'static str, String)> {
        let at = self.me.goal();
        let zone = land().zone(at);
        let away = |place: &&'static Place| {
            let cell = zone.cell(place.pos);
            ((cell.x - at.x).abs() + (cell.y - at.y).abs(), cell)
        };
        let place = zone.places.iter().min_by_key(|place| away(place).0)?;
        let (_, cell) = away(&place);
        let part = |by: i32, more: &str, less: &str| {
            (by != 0).then(|| format!("{} {}", by.abs(), if by > 0 { more } else { less }))
        };
        let way = [
            part(cell.x - at.x, "right", "left"),
            part(cell.y - at.y, "down", "up"),
        ];
        let way: Vec<_> = way.into_iter().flatten().collect();
        Some((place.name, way.join(", ")))
    }

    /// Where the player is and what they can do there, for a screen reader.
    pub fn spoken(&self, cx: &App) -> String {
        if !self.arrived {
            return "Crossing the barrier".into();
        }
        let mut said = vec![land().zone(self.me.goal()).name.to_string()];
        if let Some(place) = self.place() {
            said.push(place.name.into());
            said.push(match self.story_action(cx) {
                Some(StoryAction::Talk) => "F: talk".into(),
                Some(StoryAction::Duel) => "F: duel".into(),
                None if matches!(place.kind, PlaceKind::Encounter { .. }) => "F: challenge".into(),
                None => place.about.to_string(),
            });
        } else if let Some((name, way)) = self.nearest() {
            said.push(format!("{name}: {way}"));
        }
        said.extend(self.notice.as_ref().map(|(text, _)| text.clone()));
        said.join(". ")
    }

    /// The place the player stands at, and what they can do there.
    fn place_panel(&self, place: &'static Place, cx: &mut Context<Self>) -> AnyElement {
        let story = self.story_action(cx);
        let offer = self.errands.offer(place);
        // The key does the errand only if the story wants nothing here.
        let (label, missing) = match offer.as_ref().map(|offer| &offer.action) {
            Some(Ok(label)) => (Some(*label), None),
            Some(Err(missing)) => (None, Some(missing.clone())),
            None => (None, None),
        };
        let words = offer.map_or_else(
            || place.about.to_string(),
            |Offer { words, .. }| match words == place.about {
                true => words.to_string(),
                false => format!("“{words}”"),
            },
        );
        let second = label.filter(|_| story.is_some()).map(|label| {
            theme::secondary("place-errand", label).on_click(cx.listener(|this, _, _, cx| {
                this.do_errand();
                cx.notify();
            }))
        });
        let action = match (story, place.kind) {
            (Some(StoryAction::Talk), _) => Some("Talk"),
            (Some(StoryAction::Duel), _) => Some("Duel"),
            (None, PlaceKind::Encounter { .. }) => Some("Challenge"),
            (None, _) if label.is_some() => label,
            (None, _) if self.has_feast(place) => Some("Join the feast"),
            (None, _) if self.takes_offerings(place) => Some("Give 10"),
            _ => None,
        };
        let at = div().absolute().left_0().right_0().flex();
        let wide = px(theme::scaled(460.0));
        // Large text needs the whole side beside the chat.
        let (at, wide) = match theme::is_large() {
            true => (
                at.bottom(theme::u(70.0)).justify_end().pr_4(),
                wide.min(theme::wide(2000.0) - px(theme::scaled(306.0))),
            ),
            false => (at.bottom(px(PLACE_ABOVE)).justify_center(), wide),
        };
        at.child(
            theme::panel_of(theme::accent())
                .occlude()
                .w(wide)
                .p_4()
                .flex()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(theme::title(place.name).text_xl())
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(theme::soft()))
                                .child(theme::words(words)),
                        )
                        .children(missing.map(|missing| {
                            div()
                                .pt_1()
                                .text_sm()
                                .text_color(rgb(theme::accent()))
                                .child(theme::words(missing))
                        }))
                        .children(second.map(|button| div().pt_2().flex().child(button))),
                )
                .children(action.map(|label| {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .child(
                            theme::primary("place-action", label)
                                .px_5()
                                .on_click(cx.listener(|this, _, _, cx| this.act(cx))),
                        )
                        .child(theme::keycap("F"))
                })),
        )
        .into_any_element()
    }
}

impl Render for ZoneMap {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.tell(now);
        self.notice
            .take_if(|(_, since)| !self.offline && now.duration_since(*since) > NOTICE_FOR);
        let screen = div()
            .size_full()
            .relative()
            .bg(rgb(theme::page()))
            .text_color(rgb(theme::ink()));
        if !self.arrived {
            let status = match &self.notice {
                Some((why, _)) => format!("Cannot reach Gensokyo: {why}. Trying again…"),
                None => "Crossing the barrier…".into(),
            };
            return screen
                .flex()
                .items_center()
                .justify_center()
                .children(art::backdrop_layer("title"))
                .child(theme::shade(0.0, 0x90, 0x90))
                .child(theme::title(status).text_xl())
                .into_any_element();
        }
        let camera = self.me.position(now);
        let zone = land().zone(Coord::new(camera.0.round() as i32, camera.1.round() as i32));
        if self.region.is_none_or(|(region, _)| region.id != zone.id) {
            theme::set_place(zone.id);
            self.region = Some((zone, now));
        }
        let banner = self.banner(now);
        let walking = self.me.walking(now);
        // The light and the air are never still.
        window.request_animation_frame();

        let mut figures = vec![Figure {
            at: self.me.position(now),
            pose: self.me.pose(now),
            look: self.look,
            name: None,
            own: true,
        }];
        figures.extend(self.others.iter().map(|(number, (name, walker))| Figure {
            at: walker.position(now),
            pose: walker.pose(now),
            look: Look::of_player(*number),
            name: Some(name.clone()),
            own: false,
        }));
        // The land moves under the mouse while the player walks.
        let hover = self.hover.filter(|_| !walking);
        let painted = self.view.clone();
        let map = div()
            .id("land")
            .absolute()
            .inset_0()
            .cursor_pointer()
            .child(
                gpui::canvas(
                    move |bounds, _, _| {
                        let view = View::around(camera, bounds);
                        painted.set(Some(view));
                        view
                    },
                    move |bounds, view, window, cx| {
                        zone_art::paint(bounds, view, figures, hover, window, cx)
                    },
                )
                .size_full(),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.me.walking(Instant::now()) {
                    return;
                }
                let from = this.me.goal();
                let reached =
                    |cell: &Coord| chebyshev(from, *cell) < STRIDE && route(from, *cell).is_some();
                let cell = this.cell_under(event.position);
                let cell = cell.filter(|c| this.hover == Some(*c) || reached(c));
                if this.hover != cell {
                    this.hover = cell;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if let Some(player) = this.player_under(event.position) {
                        let _ = this.picked.send(player);
                    } else if let Some(cell) = this.cell_under(event.position) {
                        this.walk_to(cell);
                        cx.notify();
                    }
                }),
            );
        let place = self.place();
        let notice = self.notice.as_ref().map(|(text, _)| {
            let text = match self.offline {
                true => format!("Connection lost: {text}. Trying again…"),
                false => text.clone(),
            };
            div()
                .absolute()
                .top_4()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    theme::note_of(theme::accent())
                        .px_4()
                        .py_2()
                        .text_sm()
                        .child(div().relative().child(theme::words(text))),
                )
        });
        screen
            .child(map)
            .children(banner)
            .children(place.map(|place| self.place_panel(place, cx)))
            .children(notice)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> (ZoneMap, mpsc::UnboundedReceiver<WorldCommand>) {
        let (commands, sent) = mpsc::unbounded_channel();
        let (challenge, _) = mpsc::unbounded_channel();
        let (picked, _) = mpsc::unbounded_channel();
        (
            ZoneMap::new(commands, challenge, picked, mpsc::unbounded_channel().0),
            sent,
        )
    }

    fn here(cell: Coord) -> Location {
        Location {
            zone_id: land().zone(cell).id.into(),
            cell: Some(hakurei_client::world::Coord {
                x: cell.x,
                y: cell.y,
            }),
            place_id: String::new(),
            battle_id: None,
        }
    }

    fn step(x: i32, y: i32) -> Coord {
        Coord::new(SHRINE_CELL.x + x, SHRINE_CELL.y + y)
    }

    #[test]
    fn walkers_turn_without_leaving_the_grid() {
        let start = Instant::now();
        let mut walker = Walker::at(Coord::new(0, 0), start);
        walker.walk(vec![Coord::new(1, 0), Coord::new(2, 0)], start);
        let now = start + STEP / 2;
        assert_eq!(walker.position(now), (0.5, 0.0));
        assert_eq!(walker.next_cell(now), Coord::new(1, 0));
        walker.walk(vec![Coord::new(1, 1)], now);
        let (x, y) = walker.position(now);
        assert!((x - 0.5).abs() < 0.01 && y == 0.0, "no jump: {x},{y}");
        let end = now + STEP * 3;
        assert!(!walker.walking(end));
        assert_eq!(walker.position(end), (1.0, 1.0));
    }

    #[test]
    fn a_click_on_a_person_leads_next_to_them() {
        let (reimu, _) = zone_art::places()
            .find(|(_, p)| p.id == "shrine_reimu")
            .unwrap();
        let path = route(SHRINE_CELL, reimu).unwrap();
        let end = *path.last().unwrap();
        assert_eq!(land().place_at(end).unwrap().id, "shrine_reimu");
        assert!(route(SHRINE_CELL, Coord::new(0, 0)).is_none());
    }

    #[test]
    fn looks_at_the_world_do_not_undo_a_walk() {
        let (mut map, mut sent) = map();
        map.apply(WorldUpdate::Here(here(SHRINE_CELL)));
        map.walk_to(step(0, 2));
        assert!(matches!(sent.try_recv(), Ok(WorldCommand::Walk(c)) if c == step(0, 2)));
        // Sent before the server saw the walk.
        map.apply(WorldUpdate::Here(here(SHRINE_CELL)));
        assert_eq!(map.me.goal(), step(0, 2));
        map.apply(WorldUpdate::Refused("no".into()));
        map.apply(WorldUpdate::Here(here(SHRINE_CELL)));
        assert_eq!(map.me.goal(), SHRINE_CELL, "the server has the say");

        map.walking_on = false;
        map.walk_to(step(0, 2));
        assert!(sent.try_recv().is_err(), "switched off");
    }

    #[test]
    fn a_walk_waits_for_a_lost_connection() {
        let (mut map, mut sent) = map();
        map.apply(WorldUpdate::Here(here(SHRINE_CELL)));
        map.walk_to(step(0, 2));
        assert!(sent.try_recv().is_ok());
        map.apply(WorldUpdate::Unanswered);
        map.apply(WorldUpdate::Offline("gone".into()));
        assert!(!map.me.walking(Instant::now()), "they stop");
        map.apply(WorldUpdate::Here(here(SHRINE_CELL)));
        assert!(map.notice.is_none());
        assert!(matches!(sent.try_recv(), Ok(WorldCommand::Walk(c)) if c == step(0, 2)));
        assert_eq!(map.me.goal(), step(0, 2));
    }

    #[test]
    fn a_long_walk_is_told_in_parts_on_the_way() {
        let (mut map, mut sent) = map();
        let mut told = || {
            let mut cells = Vec::new();
            while let Ok(WorldCommand::Walk(cell)) = sent.try_recv() {
                cells.push(cell);
            }
            cells
        };
        map.apply(WorldUpdate::Here(here(SHRINE_CELL)));
        let village = zones().iter().find(|z| z.id == "human_village").unwrap();
        map.walk_to(village.entrance());
        let path = map.me.path.clone();
        assert!(path.len() > 3 * PART);
        assert_eq!(told(), [path[PART]]);
        map.apply(WorldUpdate::Arrived(here(path[PART])));
        assert_eq!(map.me.goal(), village.entrance(), "the walk goes on");

        let start = map.me.since;
        map.tell(start + STEP * (PART - AHEAD - 1) as u32);
        assert_eq!(told(), []);
        map.tell(start + STEP * (PART - AHEAD) as u32);
        assert_eq!(told(), [path[2 * PART]]);
        // The window was hidden for a while.
        map.tell(start + STEP * 1000);
        assert_eq!(told().last(), path.last());
    }

    #[test]
    fn a_defeat_shows_the_shrine() {
        let (mut map, _sent) = map();
        let lake = zones().iter().find(|z| z.id == "misty_lake").unwrap();
        map.apply(WorldUpdate::Here(here(lake.entrance())));
        assert!(map.notice.is_none());
        map.apply(WorldUpdate::Here(here(SHRINE_CELL)));
        assert_eq!(map.me.goal(), SHRINE_CELL);
        assert_eq!(map.notice.unwrap().0, "You wake up at the shrine.");
    }

    #[test]
    fn the_atlas_shows_a_cell_where_a_click_finds_it() {
        for zone in zones() {
            let gate = zone.entrance();
            let middle = (gate.x as f32 + 0.5, gate.y as f32 + 0.5);
            let spot = atlas::spot(middle, atlas::LARGE);
            assert_eq!(atlas::cell(spot, atlas::LARGE), gate, "{}", zone.id);
            assert!((0.0..=atlas::LARGE).contains(&spot.0));
            assert!((0.0..=atlas::LARGE / 2.0).contains(&spot.1));
        }
    }
}
