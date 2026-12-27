//! The world screen: the player walks through the zone they are in, meets who
//! else is there, and challenges the encounters.
//!
//! The server decides where everybody stands. The client walks ahead of the
//! answer, because it knows the same maps, and corrects itself if the server
//! disagrees.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, PathBuilder,
    Pixels, Point, Render, StatefulInteractiveElement, Styled, div, point, px, rgb, rgba,
};
use hakurei_client::world::{Location, Occupant};
use hakurei_content::{Place, PlaceKind, ZONE_SHRINE, ZONES, Zone, find_zone};
use hakurei_core::world::grid::Coord;
use tokio::sync::mpsc;

use crate::world_link::{WorldCommand, WorldUpdate};
use crate::zone_art::{self, Figure, Look, View};
use crate::{art, theme};

/// How long one step takes.
const STEP: Duration = Duration::from_millis(150);
/// How long a notice stays.
const NOTICE_FOR: Duration = Duration::from_secs(5);

/// Somebody who stands on a cell or walks along a path.
struct Walker {
    /// From where they were to where they are going.
    path: Vec<Coord>,
    since: Instant,
}

impl Walker {
    fn at(cell: Coord, now: Instant) -> Self {
        Self {
            path: vec![cell],
            since: now,
        }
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

    /// How far the step they are on lifts them off the ground.
    fn hop(&self, now: Instant) -> f32 {
        (self.step(now).1 * std::f32::consts::PI).sin() * 4.0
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
        let (i, done) = self.step(now);
        let mut path = vec![self.path[i]];
        path.extend(self.path.get(i + 1));
        path.extend(route);
        self.path = path;
        self.since = now - STEP.mul_f32(done);
    }
}

/// Where a click on `cell` leads: there, or next to the place that covers it.
fn route(zone: &Zone, from: Coord, cell: Coord) -> Option<Vec<Coord>> {
    let covered = zone
        .places
        .iter()
        .any(|p| p.cell() == cell && !matches!(p.kind, PlaceKind::Exit { .. }));
    if !covered {
        return zone.path(from, cell);
    }
    (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| Coord::new(cell.x + dx, cell.y + dy)))
        .filter(|beside| zone.walkable(*beside))
        .filter_map(|beside| zone.path(from, beside))
        // In front of the place rather than behind it, if both are as near.
        .min_by_key(|path| (path.len(), path.last().map(|c| -(c.x + c.y))))
}

pub struct ZoneMap {
    /// The zone on screen, once the server has said where the player is.
    zone: Option<&'static Zone>,
    me: Walker,
    look: Look,
    others: HashMap<String, Walker>,
    /// Walks the server has not answered. Until it has, a regular look at the
    /// world may still show the position before them.
    unanswered: u32,
    /// The player is on the way out of the zone, so clicks have to wait.
    leaving: bool,
    /// The zone behind the exit, shown when the player reaches it.
    arriving: Option<(&'static Zone, Coord)>,
    hover: Option<Coord>,
    notice: Option<(String, Instant)>,
    offline: bool,
    /// Where the map was last painted.
    view: Rc<Cell<Option<View>>>,
    commands: mpsc::UnboundedSender<WorldCommand>,
    challenge: mpsc::UnboundedSender<&'static Place>,
}

impl ZoneMap {
    pub fn new(
        commands: mpsc::UnboundedSender<WorldCommand>,
        challenge: mpsc::UnboundedSender<&'static Place>,
    ) -> Self {
        Self {
            zone: None,
            me: Walker::at(Coord::default(), Instant::now()),
            look: Look::of_class(hakurei_core::world::REIMU),
            others: HashMap::new(),
            unanswered: 0,
            leaving: false,
            arriving: None,
            hover: None,
            notice: None,
            offline: false,
            view: Rc::default(),
            commands,
            challenge,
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
        match self.zone?.place_at(self.me.goal())?.kind {
            PlaceKind::Encounter { scenario } => Some(scenario),
            _ => None,
        }
    }

    pub fn apply(&mut self, update: WorldUpdate) {
        let now = Instant::now();
        match update {
            WorldUpdate::Arrived(there) => {
                self.offline = false;
                self.unanswered = self.unanswered.saturating_sub(1);
                if self.unanswered == 0 {
                    self.settle(there, now);
                }
            }
            WorldUpdate::Here(here) => {
                self.offline = false;
                if self.unanswered == 0 && self.arriving.is_none() {
                    self.settle(here, now);
                }
            }
            WorldUpdate::Others(others) if self.arriving.is_none() => self.meet(others, now),
            WorldUpdate::Others(_) | WorldUpdate::Level(_) => {}
            WorldUpdate::Refused(why) => {
                self.unanswered = self.unanswered.saturating_sub(1);
                self.leaving = false;
                self.notice = Some((why, now));
            }
            WorldUpdate::Offline(why) => {
                self.offline = true;
                self.notice = Some((why, now));
            }
        }
    }

    /// The server says where the player is.
    fn settle(&mut self, there: Location, now: Instant) {
        let Some(zone) = find_zone(&there.zone_id) else {
            self.notice = Some(("Update the game to see this zone.".into(), now));
            return;
        };
        let cell = there.cell.unwrap_or_default();
        let cell = Coord::new(cell.x, cell.y);
        match self.zone {
            Some(here) if here.id == zone.id => {
                self.leaving = false;
                if self.me.goal() != cell {
                    self.me = Walker::at(cell, now);
                }
            }
            Some(_) if self.leaving => self.arriving = Some((zone, cell)),
            before => {
                self.enter(zone, cell, now);
                if before.is_some() && zone.id == ZONE_SHRINE {
                    self.notice = Some(("You wake up at the shrine.".into(), now));
                }
            }
        }
    }

    fn enter(&mut self, zone: &'static Zone, cell: Coord, now: Instant) {
        self.zone = Some(zone);
        self.me = Walker::at(cell, now);
        self.others.clear();
        self.leaving = false;
        self.arriving = None;
        self.hover = None;
        self.notice = None;
    }

    fn meet(&mut self, others: Vec<Occupant>, now: Instant) {
        let Some(zone) = self.zone else { return };
        let mut before = std::mem::take(&mut self.others);
        for other in others {
            let cell = other.cell.unwrap_or_default();
            let cell = Coord::new(cell.x, cell.y);
            let walker = match before.remove(&other.subject) {
                Some(mut walker) => {
                    if walker.goal() != cell {
                        match zone.path(walker.next_cell(now), cell) {
                            Some(route) => walker.walk(route, now),
                            None => walker = Walker::at(cell, now),
                        }
                    }
                    walker
                }
                None => Walker::at(cell, now),
            };
            self.others.insert(other.subject, walker);
        }
    }

    fn send(&mut self, command: WorldCommand) {
        self.unanswered += 1;
        let _ = self.commands.send(command);
    }

    /// Walk to a cell, and out of the zone if it is an exit.
    fn walk_to(&mut self, cell: Coord) {
        let now = Instant::now();
        let Some(zone) = self.zone.filter(|_| !self.leaving) else {
            return;
        };
        let Some(route) = route(zone, self.me.next_cell(now), cell) else {
            return;
        };
        self.me.walk(route, now);
        let goal = self.me.goal();
        self.leaving = matches!(
            zone.place_at(goal).map(|p| p.kind),
            Some(PlaceKind::Exit { .. })
        );
        self.send(WorldCommand::Walk(goal));
    }

    fn travel_to(&mut self, zone: &str) {
        let now = Instant::now();
        let Some(here) = self.zone.filter(|_| !self.leaving) else {
            return;
        };
        let Some(exit) = here.exit_to(zone) else {
            return;
        };
        if let Some(route) = here.path(self.me.next_cell(now), exit.cell()) {
            self.me.walk(route, now);
            self.leaving = true;
            self.send(WorldCommand::Travel(zone.into()));
        }
    }

    fn cell_under(&self, position: Point<Pixels>) -> Option<Coord> {
        Some(self.view.get()?.pick(self.zone?, position))
    }

    fn zone_panel(&self, zone: &'static Zone) -> AnyElement {
        let company = match self.others.len() {
            0 => "Nobody else is here.".to_string(),
            1 => "1 other player is here.".to_string(),
            n => format!("{n} other players are here."),
        };
        panel()
            .left_4()
            .top_4()
            .w(px(290.0))
            .child(theme::title(zone.name).text_2xl())
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::MUTED))
                    .child(zone.about),
            )
            .child(div().text_sm().text_color(rgb(theme::ALLY)).child(company))
            .into_any_element()
    }

    /// All of Gensokyo, with the ways between the zones.
    fn world_panel(&self, here: &'static Zone, cx: &mut Context<Self>) -> AnyElement {
        const SIZE: (f32, f32) = (290.0, 165.0);
        let spot = |zone: &Zone| {
            (
                12.0 + zone.at.0 as f32 / 100.0 * (SIZE.0 - 24.0),
                4.0 + zone.at.1 as f32 / 100.0 * (SIZE.1 - 24.0),
            )
        };
        let roads = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for zone in ZONES {
                    // Each road once.
                    let links = zone.links.iter().filter(|link| **link > zone.id);
                    for link in links.filter_map(|link| find_zone(link)) {
                        let open = zone.id == here.id || link.id == here.id;
                        let mut path = PathBuilder::stroke(px(if open { 2.0 } else { 1.0 }));
                        let end = |zone| {
                            let (x, y) = spot(zone);
                            bounds.origin + point(px(x), px(y))
                        };
                        path.move_to(end(zone));
                        path.line_to(end(link));
                        if let Ok(path) = path.build() {
                            window.paint_path(
                                path,
                                rgb(if open { theme::GOLD } else { theme::LINE }),
                            );
                        }
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let zones = ZONES.iter().map(|zone| {
            let (x, y) = spot(zone);
            let is_here = zone.id == here.id;
            let linked = here.links.contains(&zone.id);
            let color = if is_here {
                theme::GOLD
            } else if linked {
                theme::TEXT
            } else {
                0x8f87a8
            };
            const LABEL: f32 = 104.0;
            div()
                .id(zone.id)
                .absolute()
                .left(px((x - LABEL / 2.0).clamp(-6.0, SIZE.0 - LABEL + 6.0)))
                .top(px(y - 5.0))
                .w(px(LABEL))
                .flex()
                .flex_col()
                .items_center()
                .text_color(rgb(color))
                .child(
                    div()
                        .size(px(10.0))
                        .rounded_full()
                        .bg(rgb(color))
                        .border_2()
                        .border_color(rgb(theme::NIGHT)),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .line_height(px(12.0))
                        .text_center()
                        .child(zone.name),
                )
                .when(linked, |label| {
                    label
                        .cursor_pointer()
                        .hover(|style| style.text_color(rgb(theme::GOLD)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.travel_to(zone.id);
                            cx.notify();
                        }))
                })
        });
        panel()
            .right_16()
            .top_4()
            .child(
                div()
                    .relative()
                    .w(px(SIZE.0))
                    .h(px(SIZE.1))
                    .child(roads)
                    .children(zones),
            )
            .into_any_element()
    }

    /// The place the player stands at, and what they can do there.
    fn place_panel(&self, place: &'static Place, cx: &mut Context<Self>) -> AnyElement {
        let action = match place.kind {
            PlaceKind::Encounter { .. } => Some("Challenge"),
            PlaceKind::Exit { .. } => Some("Go"),
            PlaceKind::Person | PlaceKind::Landmark => None,
        };
        theme::paper()
            .border_color(rgb(theme::VERMILION))
            .absolute()
            .occlude()
            .left_4()
            .bottom_4()
            .w(px(360.0))
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .child(theme::title(place.name).text_xl())
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::SUMI_SOFT))
                    .child(place.about),
            )
            .children(action.map(|label| {
                theme::primary("place-action", label).on_click(cx.listener(
                    move |this, _, _, cx| {
                        match place.kind {
                            PlaceKind::Encounter { .. } => {
                                let _ = this.challenge.send(place);
                            }
                            _ => this.walk_to(place.cell()),
                        }
                        cx.notify();
                    },
                ))
            }))
            .into_any_element()
    }
}

fn panel() -> gpui::Div {
    div()
        .absolute()
        .occlude()
        .p_3()
        .flex()
        .flex_col()
        .gap_1()
        .rounded_sm()
        .border_1()
        .border_color(rgb(theme::LINE))
        .bg(rgba(theme::NIGHT << 8 | 0xd8))
}

impl Render for ZoneMap {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if let Some((zone, cell)) = self.arriving.filter(|_| !self.me.walking(now)) {
            self.enter(zone, cell, now);
        }
        self.notice
            .take_if(|(_, since)| !self.offline && now.duration_since(*since) > NOTICE_FOR);
        let screen = div()
            .size_full()
            .relative()
            .bg(rgb(theme::NIGHT))
            .text_color(rgb(theme::TEXT));
        let Some(zone) = self.zone else {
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
        };
        let walking = self.me.walking(now);
        if walking || self.others.values().any(|w| w.walking(now)) {
            window.request_animation_frame();
        }

        let mut figures = vec![Figure {
            at: self.me.position(now),
            hop: self.me.hop(now),
            look: self.look,
            name: None,
            own: true,
        }];
        figures.extend(self.others.iter().map(|(name, walker)| Figure {
            at: walker.position(now),
            hop: walker.hop(now),
            look: Look::of_player(name),
            name: Some(name.clone().into()),
            own: false,
        }));
        let from = self.me.goal();
        let hover = self
            .hover
            .filter(|cell| !self.leaving && route(zone, from, *cell).is_some());
        let painted = self.view.clone();
        let map = div()
            .id("zone")
            .absolute()
            .inset_0()
            .cursor_pointer()
            .child(
                gpui::canvas(
                    move |bounds, _, _| {
                        let view = View::fit(zone, bounds);
                        painted.set(Some(view));
                        view
                    },
                    move |_, view, window, cx| {
                        zone_art::paint(zone, view, figures, hover, window, cx)
                    },
                )
                .size_full(),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                let cell = this.cell_under(event.position);
                if this.hover != cell {
                    this.hover = cell;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if let Some(cell) = this.cell_under(event.position) {
                        this.walk_to(cell);
                        cx.notify();
                    }
                }),
            );
        let place = zone
            .place_at(self.me.goal())
            .filter(|_| !walking && !self.leaving);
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
                    div()
                        .px_4()
                        .py_2()
                        .rounded_sm()
                        .bg(rgba(theme::NIGHT << 8 | 0xd8))
                        .text_sm()
                        .child(text),
                )
        });
        screen
            .children(art::backdrop_layer(zone.id))
            // The land has to stand out from the view behind it.
            .child(theme::shade(0.0, 0x70, 0xc0))
            .child(map)
            .child(self.zone_panel(zone))
            .child(self.world_panel(zone, cx))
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
        (ZoneMap::new(commands, challenge), sent)
    }

    fn location(zone: &str, x: i32, y: i32) -> Location {
        Location {
            zone_id: zone.into(),
            cell: Some(hakurei_client::world::Coord { x, y }),
            place_id: String::new(),
            battle_id: None,
        }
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
        let zone = find_zone(ZONE_SHRINE).unwrap();
        let reimu = zone.places.iter().find(|p| p.id == "shrine_reimu").unwrap();
        let path = route(zone, zone.entrance(), reimu.cell()).unwrap();
        let end = *path.last().unwrap();
        assert_eq!(zone.place_at(end).unwrap().id, "shrine_reimu");
        assert!(route(zone, zone.entrance(), Coord::new(0, 0)).is_none());
    }

    #[test]
    fn looks_at_the_world_do_not_undo_a_walk() {
        let (mut map, mut sent) = map();
        map.apply(WorldUpdate::Here(location(ZONE_SHRINE, 7, 3)));
        map.walk_to(Coord::new(7, 5));
        assert!(matches!(sent.try_recv(), Ok(WorldCommand::Walk(c)) if c == Coord::new(7, 5)));
        // Sent before the server saw the walk.
        map.apply(WorldUpdate::Here(location(ZONE_SHRINE, 7, 3)));
        assert_eq!(map.me.goal(), Coord::new(7, 5));
        map.apply(WorldUpdate::Refused("no".into()));
        map.apply(WorldUpdate::Here(location(ZONE_SHRINE, 7, 3)));
        assert_eq!(map.me.goal(), Coord::new(7, 3), "the server has the say");
    }

    #[test]
    fn the_next_zone_waits_until_the_exit_is_reached() {
        let (mut map, _sent) = map();
        map.apply(WorldUpdate::Here(location(ZONE_SHRINE, 7, 3)));
        map.travel_to("misty_lake");
        map.apply(WorldUpdate::Arrived(location("misty_lake", 17, 11)));
        assert_eq!(map.zone.unwrap().id, ZONE_SHRINE);
        assert!(map.arriving.is_some());
        map.walk_to(Coord::new(7, 3));
        assert_eq!(map.me.goal(), Coord::new(7, 0), "clicks wait");
    }

    #[test]
    fn a_defeat_shows_the_shrine() {
        let (mut map, _sent) = map();
        map.apply(WorldUpdate::Here(location("misty_lake", 13, 8)));
        map.apply(WorldUpdate::Here(location(ZONE_SHRINE, 7, 0)));
        assert_eq!(map.zone.unwrap().id, ZONE_SHRINE);
        assert_eq!(map.notice.unwrap().0, "You wake up at the shrine.");
    }
}
