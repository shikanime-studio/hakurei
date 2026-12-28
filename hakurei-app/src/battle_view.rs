//! gpui battle view: turn strip on top, isometric board in the middle, the
//! active character's hand at the bottom.
//!
//! Tiles and characters are gpui images; highlights are diamonds painted on
//! one canvas between them. Mouse input goes through `Board::cell_at`, because
//! the bounding boxes of neighbouring diamonds overlap.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::StyledImage;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Path, PathBuilder, Pixels, Point, Render, StatefulInteractiveElement, Styled, WeakEntity, div,
    point, px, rgb, rgba,
};
use tokio::sync::mpsc;

use crate::art;
use crate::board::Board;
use crate::char_select::character_name;
use crate::danmaku::{self, VOLLEY};
use crate::deck::{aoe_label, effect_label};
use crate::net::{Command, ProjectionWorld};
use crate::people::{self, Facing, Pose};
use crate::scenery::mix;
use crate::stances::Stances;
use crate::theme::{self, ALLY, FOE, GOLD, LINE, MUTED, NIGHT, PANEL, TEXT};
use hakurei_client::world::{DeclaredCard, EntityState, SpellcardInfo};
use hakurei_content::{Place, PlaceKind, ZONES};
use hakurei_core::world::Coord;
use hakurei_core::world::character::{
    SpellEffect, Spellcard, is_player_faction, spellcards_for_class,
};
use hakurei_core::world::grid::{AoeShape, chebyshev, pathfind, reachable_cells};

/// Cells an announced card will hit, and cells of lingering glyphs.
const DANGER: u32 = 0xff2d95;
const GLYPH_FOE: u32 = 0x9b3fd6a0;
const GLYPH_ALLY: u32 = 0x3fc9b8a0;

/// Height kept for the turn strip and prompt, and for the hand.
const TOP_H: f32 = 96.0;
const HAND_H: f32 = 164.0;

/// How long End turn stays disabled when no snapshot answers it.
const END_TURN_WAIT: Duration = Duration::from_secs(3);

/// How long End turn stays disabled in any case. The answer can arrive between
/// the clicks of a double click.
const END_TURN_SETTLE: Duration = Duration::from_millis(600);

pub struct BattleScreen {
    world: Option<ProjectionWorld>,
    /// Armed hand card (click a card, then a board cell to cast).
    selected: Option<usize>,
    /// Story intro for the current zone's encounter (shown once per battle).
    pub intro: Option<String>,
    /// Scenario name behind the intro/epilogue.
    scenario: Option<String>,
    seen_intro: bool,
    /// Outgoing commands (move / cast / end turn).
    cmd_tx: mpsc::UnboundedSender<Command>,
    /// The player challenges the same encounter again.
    again_tx: mpsc::UnboundedSender<()>,
    /// The player goes back to the world.
    leave_tx: mpsc::UnboundedSender<()>,
    /// Currently hovered cell.
    hover: Option<(i32, i32)>,
    /// When End turn was sent, and whether a snapshot has answered it. A second click before the next snapshot would
    /// end the next character's turn too: the request names no character.
    ending_turn: Option<(Instant, bool)>,
    /// Trouble with the connection or the battle, in the player's words.
    notice: Option<String>,
    /// Window position of the board, written while it is laid out.
    board_origin: Rc<Cell<Point<Pixels>>>,
    /// The card the player last cast, until its snapshot arrives.
    casting: Option<Casting>,
    /// The spell being shown.
    spell: Option<Spell>,
    /// Where everybody looks and walks.
    stances: Stances,
    pub(crate) this: Option<WeakEntity<BattleScreen>>,
}

/// A cast sent to the server.
#[derive(Debug, Clone)]
struct Casting {
    name: String,
    cells: Vec<(i32, i32)>,
}

/// A spell card going off on screen. It never holds up play.
#[derive(Debug, Clone)]
struct Spell {
    started: Instant,
    caster: u32,
    /// Name of the card, when the client knows it.
    name: Option<String>,
    from: (i32, i32),
    cells: Vec<(i32, i32)>,
    /// Damage by the cell it was taken on.
    hits: Vec<((i32, i32), u32)>,
}

impl Spell {
    /// What its caster looks at: the first one hit, or the middle of its cells.
    fn target(&self) -> Option<(i32, i32)> {
        let hit = self.hits.first().map(|(cell, _)| *cell);
        hit.or_else(|| self.cells.get(self.cells.len() / 2).copied())
    }
}

/// How long the declaration stays up; the volley inside it is shorter.
const DECLARATION: Duration = Duration::from_millis(1700);

/// What happened between two snapshots, as a spell of whoever was acting. The
/// server sends states and not events, so this is read from the differences.
fn spell_between(
    old: &ProjectionWorld,
    new: &ProjectionWorld,
    casting: Option<Casting>,
) -> Option<Spell> {
    let caster = old.entities.iter().find(|e| e.id == old.active_entity)?;
    let mut hits = Vec::new();
    let mut touched = Vec::new();
    for before in old.entities.iter().filter(|e| e.alive) {
        let Some(after) = new.entities.iter().find(|e| e.id == before.id) else {
            continue;
        };
        let Some(cell) = before.pos.map(|p| (p.x, p.y)) else {
            continue;
        };
        if after.hp < before.hp {
            hits.push((cell, before.hp - after.hp));
        }
        let struck = after.hp < before.hp || (after.frozen && !before.frozen);
        if struck && is_player_faction(before.faction) != is_player_faction(caster.faction) {
            touched.push(cell);
        }
    }
    let show = |caster: &EntityState, name, cells, hits| {
        Some(Spell {
            started: Instant::now(),
            caster: caster.class,
            name,
            from: caster.pos.map(|p| (p.x, p.y))?,
            cells,
            hits,
        })
    };
    let card_name = |d: &DeclaredCard| d.card.as_ref().map(|c| c.name.clone());
    let by = |world: &ProjectionWorld, id| world.declared.iter().any(|d| d.caster == id);
    // An announced card goes off when its caster's next turn starts. One that
    // disappears in another turn was broken.
    let gone_off = |d: &&DeclaredCard| {
        d.caster == new.active_entity && d.caster != old.active_entity && !by(new, d.caster)
    };
    if let Some(d) = old.declared.iter().find(gone_off) {
        let owner = new.entities.iter().find(|e| e.id == d.caster && e.alive)?;
        let cells = d.cells.iter().map(|c| (c.x, c.y)).collect();
        return show(owner, card_name(d), cells, hits);
    }
    // Announcing a card only shows its name.
    if let Some(d) = new.declared.iter().find(|d| !by(old, d.caster)) {
        let owner = new.entities.iter().find(|e| e.id == d.caster)?;
        return show(owner, card_name(d), Vec::new(), Vec::new());
    }
    // A cast spends AP. Without that, an own cast was refused, or the damage
    // came from the ground or from sudden death.
    let after = new.entities.iter().find(|e| e.id == caster.id)?;
    let spent = caster.ap.checked_sub(after.ap).filter(|ap| *ap > 0)?;
    let (name, cells) = match casting {
        Some(c) => (Some(c.name), c.cells),
        None if touched.is_empty() => return None,
        None => {
            // Name an opponent's card only when one card alone fits.
            let froze = hits.is_empty();
            let mut fits = caster
                .spellcards
                .iter()
                .map(|c| hand_card(caster.class, c))
                .filter(|c| c.ap_cost == spent && matches!(c.effect, SpellEffect::Freeze) == froze);
            let name = fits.next().filter(|_| fits.next().is_none());
            (name.map(|c| c.name.to_string()), touched)
        }
    };
    show(caster, name, cells, hits)
}

/// How a finished battle ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Victory,
    Defeat,
    Draw,
}

/// The server names no winner when the last units fall together, so an empty
/// board is a draw.
fn outcome(winner: Option<u32>, entities: &[EntityState]) -> Option<Outcome> {
    match winner {
        Some(f) if is_player_faction(f) => Some(Outcome::Victory),
        Some(_) => Some(Outcome::Defeat),
        None if !entities.is_empty() && entities.iter().all(|e| !e.alive) => Some(Outcome::Draw),
        None => None,
    }
}

/// The core's view of a card the server sent. Only a glyph's duration is not on
/// the wire, so that one comes from the class table.
fn hand_card(class: u32, info: &SpellcardInfo) -> Spellcard {
    let duration = spellcards_for_class(class)
        .iter()
        .find_map(|c| match c.effect {
            SpellEffect::Glyph { duration, .. } if c.name == info.name => Some(duration),
            _ => None,
        })
        .unwrap_or(1);
    Spellcard {
        name: info.name.clone().into(),
        ap_cost: info.ap_cost,
        range: info.range,
        aoe: match info.aoe {
            0 => AoeShape::Single,
            1 => AoeShape::Cross,
            2 => AoeShape::Radius(info.aoe_radius),
            _ => AoeShape::Beam(info.aoe_radius),
        },
        effect: match info.effect {
            0 => SpellEffect::Damage(info.power),
            1 => SpellEffect::Freeze,
            2 => SpellEffect::Drain(info.power),
            3 => SpellEffect::Push(info.power),
            4 => SpellEffect::Pull(info.power),
            _ => SpellEffect::Glyph {
                damage: info.power,
                duration,
            },
        },
        cooldown: info.cooldown,
        declared: info.declared,
    }
}

fn turns(n: u32) -> String {
    format!("{n} turn{}", if n == 1 { "" } else { "s" })
}

impl BattleScreen {
    pub fn new(
        cmd_tx: mpsc::UnboundedSender<Command>,
        again_tx: mpsc::UnboundedSender<()>,
        leave_tx: mpsc::UnboundedSender<()>,
    ) -> Self {
        Self {
            world: None,
            selected: None,
            intro: None,
            scenario: None,
            seen_intro: false,
            cmd_tx,
            again_tx,
            leave_tx,
            hover: None,
            ending_turn: None,
            notice: None,
            board_origin: Rc::default(),
            casting: None,
            spell: None,
            stances: Stances::default(),
            this: None,
        }
    }

    /// Forget the last battle and wait for the first snapshot of a new one.
    pub fn open(&mut self, scenario: &str) {
        self.world = None;
        self.stances = Stances::default();
        self.selected = None;
        self.hover = None;
        self.ending_turn = None;
        self.notice = None;
        self.intro = hakurei_content::scenario_story(scenario).map(|(intro, _)| intro.into());
        self.scenario = Some(scenario.into());
        self.seen_intro = false;
    }

    /// Show a new server snapshot.
    pub fn set_world(&mut self, world: ProjectionWorld) {
        let turn_changed = self
            .world
            .as_ref()
            .is_none_or(|w| w.active_entity != world.active_entity);
        if turn_changed {
            self.selected = None;
        }
        if let Some((_, answered)) = &mut self.ending_turn {
            *answered = true;
        }
        self.notice = None;
        let casting = self.casting.take();
        let mut turned = None;
        if let Some(old) = &self.world
            && let Some(spell) = spell_between(old, &world, casting)
        {
            let caster = world.entities.iter().find(|e| e.class == spell.caster);
            if let Some((caster, target)) = caster.zip(spell.target()) {
                turned = Some((caster.id, target));
            }
            self.spell = Some(spell);
        }
        self.stances
            .see(self.world.as_ref(), &world, Instant::now());
        if let Some((caster, target)) = turned {
            self.stances.turn(caster, target);
        }
        self.world = Some(world);
    }

    /// Whether there is still something to give up.
    pub fn running(&self) -> bool {
        self.world
            .as_ref()
            .is_none_or(|w| outcome(w.winner, &w.entities).is_none())
    }

    /// Tell the player about a problem until the next snapshot arrives.
    pub fn set_notice(&mut self, notice: Option<String>) {
        self.notice = notice;
    }

    /// End turn was just sent, or nothing has answered it yet.
    fn is_ending_turn(&self) -> bool {
        self.ending_turn.is_some_and(|(sent, answered)| {
            sent.elapsed()
                < if answered {
                    END_TURN_SETTLE
                } else {
                    END_TURN_WAIT
                }
        })
    }

    fn end_turn(&mut self, cx: &mut Context<Self>) {
        // Checked here and not only when the button is drawn: several clicks
        // can arrive before the next frame.
        if self.is_ending_turn() {
            return;
        }
        self.selected = None;
        self.ending_turn = Some((Instant::now(), false));
        let _ = self.cmd_tx.send(Command::EndTurn);
        cx.notify();
        // Redraw when the button works again.
        cx.spawn(async move |this, cx| {
            for wait in [END_TURN_SETTLE, END_TURN_WAIT - END_TURN_SETTLE] {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }

    fn cell_under(&self, board: &Board, position: Point<Pixels>) -> Option<(i32, i32)> {
        let p = position - self.board_origin.get();
        board.cell_at(p.x.into(), p.y.into())
    }
}

/// A card the acting character holds.
struct HandCard {
    card: Spellcard,
    /// Own turns left before it can be cast again.
    resting: u32,
}

impl HandCard {
    fn playable(&self, ap: u32) -> bool {
        self.card.ap_cost <= ap && self.resting == 0
    }

    /// When the card can be used, and when it goes off.
    fn timing(&self) -> String {
        match (self.resting, self.card.declared, self.card.cooldown) {
            (n, ..) if n > 0 => format!("resting, {} left", turns(n)),
            (_, true, _) => "goes off next turn".to_string(),
            (_, _, 0) => String::new(),
            (_, _, 1) => "once per turn".to_string(),
            (_, _, n) => format!("rests {} after use", turns(n)),
        }
    }
}

/// Everything the picture needs about the acting character.
struct Turn<'a> {
    active: Option<&'a EntityState>,
    /// The acting character is one the player controls and the battle runs.
    mine: bool,
    hand: Vec<HandCard>,
    armed: Option<(usize, Spellcard)>,
    /// Cells the acting character can walk to, with the steps to take.
    paths: HashMap<(i32, i32), Vec<Coord>>,
    range: HashSet<(i32, i32)>,
}

impl<'a> Turn<'a> {
    fn new(world: &'a ProjectionWorld, selected: Option<usize>) -> Self {
        let bounds = (world.width as i32, world.height as i32);
        let active = world
            .entities
            .iter()
            .find(|e| e.alive && e.id == world.active_entity);
        let mine = active.is_some_and(|e| is_player_faction(e.faction))
            && outcome(world.winner, &world.entities).is_none();
        let hand: Vec<HandCard> = active
            .filter(|_| mine)
            .map(|e| {
                e.spellcards
                    .iter()
                    .map(|c| HandCard {
                        card: hand_card(e.class, c),
                        resting: c.resting,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let armed = selected.and_then(|i| hand.get(i).map(|c| (i, c.card.clone())));
        let mut paths = HashMap::new();
        let mut range = HashSet::new();
        if let Some((e, pos)) = active.filter(|_| mine).and_then(|e| Some((e, e.pos?))) {
            let start = Coord { x: pos.x, y: pos.y };
            let taken: HashSet<(i32, i32)> = world
                .entities
                .iter()
                .filter(|o| o.alive && o.id != e.id)
                .filter_map(|o| o.pos.map(|p| (p.x, p.y)))
                .collect();
            let occupied = |c: Coord| taken.contains(&(c.x, c.y));
            if let Some((_, card)) = &armed {
                range = (0..bounds.1)
                    .flat_map(|y| (0..bounds.0).map(move |x| Coord { x, y }))
                    .filter(|c| chebyshev(start, *c) <= card.range)
                    // A beam needs a direction.
                    .filter(|c| !matches!(card.aoe, AoeShape::Beam(_)) || *c != start)
                    .map(|c| (c.x, c.y))
                    .collect();
            } else if !e.frozen {
                for cell in reachable_cells(start, e.mp, occupied, bounds) {
                    if let Some(path) = pathfind(start, cell, e.mp, occupied, bounds)
                        && !path.is_empty()
                    {
                        paths.insert((cell.x, cell.y), path);
                    }
                }
            }
        }
        Self {
            active,
            mine,
            hand,
            armed,
            paths,
            range,
        }
    }

    /// What a click on this cell does, if anything.
    fn command(&self, (x, y): (i32, i32)) -> Option<Command> {
        let id = self.active?.id;
        let wire = |c: &Coord| hakurei_client::world::Coord { x: c.x, y: c.y };
        match &self.armed {
            Some((i, _)) => self.range.contains(&(x, y)).then(|| Command::Cast {
                caster: id,
                card_index: *i as u32,
                target: wire(&Coord { x, y }),
            }),
            None => self.paths.get(&(x, y)).map(|path| Command::Move {
                actor: id,
                path: path.iter().map(wire).collect(),
            }),
        }
    }
}

/// Whether a unit of the player's side has this id.
fn ours(world: &ProjectionWorld, id: u32) -> bool {
    world
        .entities
        .iter()
        .any(|e| e.id == id && is_player_faction(e.faction))
}

/// The announced card a player should react to, if there is one. A
/// foe's comes before the player's own.
fn warning(world: &ProjectionWorld) -> Option<(String, u32)> {
    if outcome(world.winner, &world.entities).is_some() {
        return None;
    }
    let d = world
        .declared
        .iter()
        .max_by_key(|d| !ours(world, d.caster))?;
    let caster = world.entities.iter().find(|e| e.id == d.caster)?;
    let (name, card) = (character_name(caster.class), &d.card.as_ref()?.name);
    Some(if is_player_faction(caster.faction) {
        (
            format!("{card} goes off when {name}'s next turn starts"),
            0x8a6a1f,
        )
    } else {
        (
            format!(
                "{name} declares {card}! Leave the marked cells, or deal {} damage to {name} to break it",
                d.guard
            ),
            0xa3216a,
        )
    })
}

fn side_color(e: &EntityState) -> u32 {
    if is_player_faction(e.faction) {
        ALLY
    } else {
        FOE
    }
}

fn hp_bar(e: &EntityState, width: f32, height: f32) -> AnyElement {
    let share = e.hp as f32 / e.max_hp.max(1) as f32;
    div()
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .bg(rgb(0x0b0c0f))
        .border_1()
        .border_color(rgb(0x0b0c0f))
        .child(
            div()
                .h_full()
                .w(px((width - 2.0) * share.clamp(0.0, 1.0)))
                .rounded_full()
                .bg(rgb(side_color(e))),
        )
        .into_any_element()
}

/// A class's figure, or a coloured disc for a class without one.
fn figure(e: &EntityState, width: f32) -> AnyElement {
    match art::class_figure(e.class, width * 4.0 / 3.0) {
        Some(image) => gpui::img(image)
            .w(px(width))
            .h(px(width * 4.0 / 3.0))
            .into_any_element(),
        None => div()
            .w(px(width))
            .h(px(width))
            .rounded_full()
            .bg(rgb(side_color(e)))
            .into_any_element(),
    }
}

/// Somebody on the board as pixel art, `unit` logical pixels for each of its own.
/// Their feet are at the middle of the lower edge of a box of this size.
fn standing_figure(
    e: &EntityState,
    zone: &'static str,
    pose: Pose,
    (wide, high): (f32, f32),
    unit: f32,
) -> AnyElement {
    let name = art::class_name(e.class);
    let Some(image) = name.and_then(|name| people::sprite(zone, name, pose, 0)) else {
        return figure(e, wide);
    };
    let pad = crate::diorama::PAD * 2;
    let size = (
        (people::WIDE + pad) as f32 * unit,
        (people::HIGH + pad) as f32 * unit,
    );
    let below = (people::BELOW + pad / 2) as f32 * unit;
    let shadow = crate::diorama::glow_of(crate::diorama::SHADOW);
    div()
        .relative()
        .w(px(wide))
        .h(px(high))
        .children(shadow.map(|image| {
            gpui::img(image)
                .absolute()
                .left(px(wide * 0.5 - 24.0 * unit))
                .top(px(high - 14.0 * unit))
                .w(px(58.0 * unit))
                .h(px(26.0 * unit))
                .object_fit(gpui::ObjectFit::Fill)
        }))
        .child(
            gpui::img(image)
                .absolute()
                .left(px((wide - size.0) / 2.0))
                .top(px(high + below - size.1))
                .w(px(size.0))
                .h(px(size.1)),
        )
        .into_any_element()
}

/// The diamond of one cell, shrunk by `inset` pixels at the sides.
fn diamond(
    board: &Board,
    origin: Point<Pixels>,
    cell: (i32, i32),
    inset: f32,
) -> Option<Path<Pixels>> {
    let (cx, cy) = board.center(cell.0, cell.1);
    let (w, h) = (
        board.tile_w / 2.0 - inset,
        board.tile_h() / 2.0 - inset / 2.0,
    );
    let at = |dx: f32, dy: f32| origin + point(px(cx + dx), px(cy + dy));
    let mut path = PathBuilder::fill();
    path.move_to(at(0.0, -h));
    path.line_to(at(w, 0.0));
    path.line_to(at(0.0, h));
    path.line_to(at(-w, 0.0));
    path.close();
    path.build().ok()
}

/// The battlefield: a slab of flat tiles in the zone's colours.
fn paint_ground(
    window: &mut gpui::Window,
    board: &Board,
    origin: Point<Pixels>,
    ground: theme::Ground,
    zone: &'static str,
) {
    let (w, h) = (board.tile_w / 2.0, board.tile_h() / 2.0);
    let corner = |x: i32, y: i32, dx: f32, dy: f32| {
        let (cx, cy) = board.center(x, y);
        origin + point(px(cx + dx), px(cy + dy))
    };
    let (last_x, last_y) = (board.width - 1, board.height - 1);
    let depth = point(px(0.0), px(h * 0.9));
    let left = corner(0, last_y, -w, 0.0);
    let bottom = corner(last_x, last_y, 0.0, h);
    let right = corner(last_x, 0, w, 0.0);
    let mut side = PathBuilder::fill();
    side.add_polygon(
        &[
            left,
            bottom,
            right,
            right + depth,
            bottom + depth,
            left + depth,
        ],
        true,
    );
    let mood = crate::diorama::mood(zone);
    // The board is a terrace above the land around it, and throws a shadow.
    let (wide, high) = board.size();
    crate::diorama::paint_at(
        window,
        crate::diorama::glow_of(crate::diorama::SHADOW | 0xd0),
        (
            f32::from(origin.x) + wide * 0.54,
            f32::from(origin.y) + high * 0.6,
        ),
        (wide * 1.7, high * 1.75),
    );
    let earth = mix(ground.side, mood.shade, 30);
    if let Ok(path) = side.build() {
        window.paint_path(path, rgb(earth));
    }
    // The left side has the light, the right one has none. Both show layers.
    let down = |p: Point<Pixels>, t: f32| p + point(px(0.0), px(h * 0.9 * t));
    for (a, b, color) in [
        (left, bottom, mix(earth, mood.sun, 26)),
        (bottom, right, mix(earth, mood.shade, 45)),
    ] {
        for (from, to, part) in [
            (0.0, 0.16, 0),
            (0.24, 0.5, 14),
            (0.56, 0.74, 30),
            (0.8, 1.0, 48),
        ] {
            let mut layer = PathBuilder::fill();
            layer.add_polygon(
                &[down(a, from), down(b, from), down(b, to), down(a, to)],
                true,
            );
            if let Ok(path) = layer.build() {
                window.paint_path(path, rgb(mix(color, mood.shade, part)));
            }
        }
    }
    let tiles = ground.tiles.map(|c| {
        let color = mix(crate::zone_art::muted(c), mood.shade, 36);
        // Nearly even: the lines between the cells show where they are.
        mix(color, crate::zone_art::grass(zone), 40)
    });
    for y in 0..board.height {
        for x in 0..board.width {
            let tile = tiles[((x + y) % 2) as usize];
            if let Some(path) = diamond(board, origin, (x, y), 0.0) {
                window.paint_path(path, rgb(mix(tile, mood.shade, 34)));
            }
            if let Some(path) = diamond(board, origin, (x, y), 1.0) {
                window.paint_path(path, rgb(tile));
            }
            let (cx, cy) = board.center(x, y);
            let middle = origin + point(px(cx), px(cy));
            let variant = (danmaku::noise((y * board.width + x) as u32, 1) * 5.0) as u32;
            crate::zone_art::paint_detail(window, zone, middle, board.tile_w, variant);
        }
    }
    // The light that falls on the duel.
    crate::diorama::paint_at(
        window,
        crate::diorama::glow_of(mood.sun << 8 | 0x70),
        (
            f32::from(origin.x) + wide * 0.4,
            f32::from(origin.y) + high * 0.38,
        ),
        (wide * 1.1, high * 1.1),
    );
}

/// A cell an announced card will hit: tinted, hatched and outlined, so that it
/// stands out by shape as well as by colour.
fn paint_danger(board: &Board, origin: Point<Pixels>, cell: (i32, i32), window: &mut gpui::Window) {
    let (cx, cy) = board.center(cell.0, cell.1);
    let (w, h) = (board.tile_w / 2.0 - 3.0, board.tile_h() / 2.0 - 1.5);
    let at = |x: f32, y: f32| origin + point(px(cx + x * w), px(cy + y * h));
    if let Some(path) = diamond(board, origin, cell, 1.5) {
        window.paint_path(path, rgba(DANGER << 8 | 0x80));
    }
    let mut lines = vec![
        [
            (0.0, -1.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (-1.0, 0.0),
            (0.0, -1.0),
        ]
        .to_vec(),
    ];
    // Hatching parallel to two of the sides.
    lines.extend([0.25, 0.5, 0.75].map(|t| vec![(t - 1.0, -t), (t, 1.0 - t)]));
    for (i, line) in lines.into_iter().enumerate() {
        let mut path = PathBuilder::stroke(px(if i == 0 { 2.5 } else { 1.0 }));
        path.move_to(at(line[0].0, line[0].1));
        for (x, y) in &line[1..] {
            path.line_to(at(*x, *y));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(if i == 0 { 0xffd0e8 } else { DANGER }));
        }
    }
}

impl Render for BattleScreen {
    fn render(&mut self, window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let Some(world) = &self.world else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(NIGHT))
                .text_color(rgb(TEXT))
                .child(
                    theme::title(
                        self.notice
                            .clone()
                            .unwrap_or_else(|| "Entering the duel…".into()),
                    )
                    .text_2xl(),
                )
                .into_any_element();
        };
        let turn = Turn::new(world, self.selected);
        let ended = outcome(world.winner, &world.entities);
        // The light and the air are never still.
        window.request_animation_frame();
        let view = window.viewport_size();
        let figure_room = 44.0;
        let board = Board::fit(
            world.width,
            world.height,
            f32::from(view.width) - 40.0,
            f32::from(view.height) - TOP_H - HAND_H - figure_room - 16.0,
        );

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(NIGHT))
            .text_color(rgb(TEXT))
            .child(self.stage(board))
            .child(theme::shade(0.0, 0x58, 0x18))
            .child(self.top_bar(world, &turn))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .items_end()
                    .pb_2()
                    .child(self.board(world, &turn, board)),
            )
            .child(self.bottom_bar(&turn))
            .children(self.notice.clone().map(|text| {
                div()
                    .absolute()
                    .top(px(TOP_H))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px_4()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(theme::VERMILION))
                            .child(text),
                    )
            }))
            .children(self.declaration())
            .children(ended.map(|o| self.result(world, o)))
            .children(
                self.intro
                    .as_ref()
                    .filter(|_| !self.seen_intro)
                    .map(|intro| self.intro_dialog(intro)),
            )
            .into_any_element()
    }
}

impl BattleScreen {
    /// The zone this battle is fought in.
    fn zone(&self) -> &'static str {
        let fought_here = |place: &Place| matches!(place.kind, PlaceKind::Encounter { scenario } if Some(scenario) == self.scenario.as_deref());
        ZONES
            .iter()
            .find(|zone| zone.places.iter().any(fought_here))
            .map_or("forest_of_magic", |zone| zone.id)
    }

    /// The land around the board.
    fn stage(&self, board: Board) -> impl IntoElement + use<> {
        let place = hakurei_content::ZONES
            .iter()
            .flat_map(|zone| zone.places.iter().map(move |place| (zone, place)))
            .find(|(_, place)| matches!(place.kind, PlaceKind::Encounter { scenario } if Some(scenario) == self.scenario.as_deref()));
        let middle = place.map_or(hakurei_content::SHRINE_CELL, |(zone, p)| zone.cell(p.pos));
        let corner = self.board_origin.clone();
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                // The land lies lower than the board.
                let corner = corner.get() + point(px(0.0), px(board.tile_h() * 0.45));
                crate::zone_art::paint_stage(bounds, board, corner, middle, window, cx);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The strip that names a spell card as it is cast.
    fn declaration(&self) -> Option<AnyElement> {
        let spell = self.spell.as_ref()?;
        let name = spell.name.as_ref()?;
        let age = spell.started.elapsed();
        if age >= DECLARATION {
            return None;
        }
        let t = age.as_secs_f32();
        let left = DECLARATION.as_secs_f32() - t;
        let slide = (1.0 - t / 0.22).max(0.0).powi(2);
        let style = danmaku::style(spell.caster);
        Some(
            div()
                .absolute()
                .top(px(TOP_H + 14.0))
                .right(px(24.0 - slide * 140.0))
                .opacity(((1.0 - slide) * (left / 0.25)).clamp(0.0, 1.0))
                .flex()
                .items_end()
                .children(
                    art::class_figure(spell.caster, 120.0)
                        .map(|f| gpui::img(f).w(px(90.0)).h(px(120.0))),
                )
                .child(
                    theme::paper()
                        .border_color(rgb(style.color))
                        .px_5()
                        .py_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(theme::SUMI_SOFT))
                                .child(format!("{} declares", character_name(spell.caster))),
                        )
                        .child(theme::title(name.clone()).text_2xl()),
                )
                .into_any_element(),
        )
    }

    /// Turn order and one line that says what to do now.
    fn top_bar(&self, world: &ProjectionWorld, turn: &Turn) -> AnyElement {
        let strip = world.entities.iter().map(|e| {
            let active = e.alive && e.id == world.active_entity;
            div()
                .w(px(132.0))
                .p_1()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(if active { GOLD } else { LINE }))
                .bg(rgb(if active { 0x453653 } else { PANEL }))
                .opacity(if e.alive { 1.0 } else { 0.35 })
                .child(figure(e, 30.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(theme::title(character_name(e.class)).text_sm())
                        .child(hp_bar(e, 78.0, 7.0)),
                )
        });
        let prompt = match (turn.active, turn.mine, &turn.armed) {
            (Some(e), true, _) if e.frozen => {
                format!("{} is frozen. End the turn.", character_name(e.class))
            }
            (Some(_), true, Some((_, card))) => {
                format!("{}: click a red cell to cast", card.name)
            }
            (Some(e), true, None) => format!(
                "{}'s turn: click a blue cell to move, or pick a card",
                character_name(e.class)
            ),
            _ if outcome(world.winner, &world.entities).is_some() => String::new(),
            (Some(e), false, _) => format!("{} is acting…", character_name(e.class)),
            (None, ..) => String::new(),
        };
        div()
            .h(px(TOP_H))
            .pt_2()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(div().flex().flex_row().gap_2().children(strip))
            .child({
                let line = div().px_4().py_1().rounded_full().text_sm();
                match warning(world).filter(|_| turn.armed.is_none()) {
                    Some((text, color)) => line.bg(rgb(color)).child(text),
                    None => line
                        .bg(rgba(NIGHT << 8 | 0xb0))
                        .opacity(if prompt.is_empty() { 0.0 } else { 1.0 })
                        .child(prompt),
                }
            })
            .into_any_element()
    }

    fn board(&self, world: &ProjectionWorld, turn: &Turn, board: Board) -> AnyElement {
        let (tile_w, tile_h) = (board.tile_w, board.tile_h());
        let zone = self.zone();
        let ground = theme::ground(zone);
        let tiles = danmaku::layer(move |bounds, window| {
            paint_ground(window, &board, bounds.origin, ground, zone);
        });

        // Highlights, bottom to top.
        let mut marks: Vec<((i32, i32), u32)> = Vec::new();
        marks.extend(turn.paths.keys().map(|c| (*c, 0x4a94ff70)));
        marks.extend(turn.range.iter().map(|c| (*c, 0xe0484870)));
        if let Some(hover) = self.hover {
            match &turn.armed {
                Some((_, card)) if turn.range.contains(&hover) => {
                    let from = turn.active.and_then(|e| e.pos).unwrap_or_default();
                    let cells = card.aoe.cells(
                        Coord {
                            x: from.x,
                            y: from.y,
                        },
                        Coord {
                            x: hover.0,
                            y: hover.1,
                        },
                        (board.width, board.height),
                    );
                    marks.extend(cells.into_iter().map(|c| ((c.x, c.y), 0xffa033c0)));
                }
                _ => {
                    // The way the character will walk.
                    let steps = turn.paths.get(&hover).into_iter().flatten();
                    marks.extend(steps.map(|c| ((c.x, c.y), 0x8fc0ffa0)));
                    marks.push((hover, 0xffffff40));
                }
            }
        }
        for g in &world.glyphs {
            let color = if is_player_faction(g.owner) {
                GLYPH_ALLY
            } else {
                GLYPH_FOE
            };
            marks.extend(g.cells.iter().map(|c| ((c.x, c.y), color)));
        }
        for e in world.entities.iter().filter(|e| e.alive) {
            if let Some(p) = e.pos {
                let alpha = if e.id == world.active_entity {
                    0xe0
                } else {
                    0x90
                };
                marks.push(((p.x, p.y), side_color(e) << 8 | alpha));
            }
        }
        let danger: HashSet<(i32, i32)> = world
            .declared
            .iter()
            .flat_map(|d| d.cells.iter().map(|c| (c.x, c.y)))
            .collect();
        let origin = self.board_origin.clone();
        let overlay = gpui::canvas(
            move |bounds, _, _| origin.set(bounds.origin),
            move |bounds, _, window, _| {
                for (cell, color) in marks {
                    if let Some(path) = diamond(&board, bounds.origin, cell, 1.5) {
                        window.paint_path(path, rgba(color));
                    }
                }
                // On top of every other mark: leaving these matters most.
                for cell in danger {
                    paint_danger(&board, bounds.origin, cell, window);
                }
            },
        )
        .absolute()
        .size_full();

        // What a marked cell does: damage of an announced card, or a glyph's
        // damage and the turns it lasts.
        let mut labels: HashMap<(i32, i32), String> = HashMap::new();
        for g in &world.glyphs {
            for c in &g.cells {
                labels.insert(
                    (c.x, c.y),
                    format!("-{} ({})", g.damage, turns(g.remaining)),
                );
            }
        }
        for d in &world.declared {
            let power = d.card.as_ref().map_or(0, |c| c.power);
            for c in d.cells.iter().filter(|_| power > 0) {
                labels.insert((c.x, c.y), format!("-{power}"));
            }
        }
        let labels = labels.into_iter().map(move |((x, y), text)| {
            let (cx, cy) = board.center(x, y);
            div()
                .absolute()
                .left(px(cx - tile_w / 2.0))
                .top(px(cy - 9.0))
                .w(px(tile_w))
                .flex()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .child(text)
        });

        // Back to front, so nearer figures cover farther ones.
        let now = Instant::now();
        // Whoever is about to cast looks at the cell under the mouse.
        let aim = self
            .hover
            .filter(|cell| turn.armed.is_some() && turn.range.contains(cell));
        let mut standing: Vec<_> = world
            .entities
            .iter()
            .filter(|e| e.alive)
            .filter_map(|e| {
                let cell = e.pos.map(|p| (p.x, p.y))?;
                let (at, mut pose) = self.stances.at(e.id, cell, now);
                if let Some(facing) = aim
                    .filter(|_| e.id == world.active_entity)
                    .and_then(|aim| Facing::towards(cell, aim))
                {
                    pose = Pose::standing(facing);
                }
                Some((e, at, pose))
            })
            .collect();
        standing.sort_by(|(_, a, _), (_, b, _)| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        // As large as the pixels of the land around them.
        let unit = tile_w / 64.0;
        let figure_w = 46.0 * unit;
        let figure_h = people::TALL as f32 * unit;
        let figures = standing.into_iter().map(move |(e, at, pose)| {
            let (cx, cy) = board.middle(at);
            // The bar is close above whoever is small, too.
            let name = art::class_name(e.class);
            let head = name.map_or(0, |name| people::TALL.saturating_sub(people::tall(name)));
            let head = head as f32 * unit;
            div()
                .absolute()
                .left(px(cx - tile_w / 2.0))
                .top(px(cy + tile_h * 0.06 - figure_h - 13.0 + head))
                .w(px(tile_w))
                .flex()
                .flex_col()
                .items_center()
                .child(hp_bar(e, tile_w * 0.6, 7.0))
                .child(
                    div()
                        .mt(px(6.0 - head))
                        .opacity(if e.frozen { 0.6 } else { 1.0 })
                        .child(standing_figure(e, zone, pose, (figure_w, figure_h), unit)),
                )
        });

        let (this_move, this_click) = (self.this.clone(), self.this.clone());
        let (w, h) = board.size();
        div()
            .id("board")
            .relative()
            .w(px(w))
            .h(px(h))
            .cursor_pointer()
            .child(tiles)
            .child(overlay)
            .children(labels)
            .children(figures)
            .children(self.effects(board))
            .child(danmaku::layer(move |_, window| {
                // Not over the cards.
                let mut whole = window.viewport_size();
                whole.height -= px(HAND_H);
                let whole = gpui::Bounds::new(Point::default(), whole);
                crate::diorama::motes(zone, whole, window);
            }))
            .on_mouse_move(move |event, _, cx| {
                let position = event.position;
                if let Some(this) = &this_move {
                    let _ = this.update(cx, |b, cx| {
                        let cell = b.cell_under(&board, position);
                        if b.hover != cell {
                            b.hover = cell;
                            cx.notify();
                        }
                    });
                }
            })
            .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                let position = event.position;
                if let Some(this) = &this_click {
                    let _ = this.update(cx, |b, cx| b.click(&board, position, cx));
                }
            })
            .into_any_element()
    }

    /// Bullets and damage numbers of the spell being shown.
    fn effects(&self, board: Board) -> Option<AnyElement> {
        let spell = self.spell.clone()?;
        let age = spell.started.elapsed();
        if age >= VOLLEY {
            return None;
        }
        let t = age.as_secs_f32();
        let (tile_w, tile_h) = (board.tile_w, board.tile_h());
        // At the height of a figure's chest, not at its feet.
        let chest = tile_h * 0.55;
        let rise = ((t - danmaku::FLIGHT) / 0.65).clamp(0.0, 1.0);
        let numbers = spell
            .hits
            .iter()
            .filter(|_| t >= danmaku::FLIGHT)
            .map(|((x, y), hp)| {
                let (cx, cy) = board.center(*x, *y);
                div()
                    .absolute()
                    .left(px(cx - tile_w / 2.0))
                    .top(px(cy - tile_h * (1.6 + rise * 0.7)))
                    .w(px(tile_w))
                    .flex()
                    .justify_center()
                    .child(
                        theme::title(hp.to_string())
                            .px_2()
                            .rounded_sm()
                            .bg(rgb(theme::VERMILION))
                            .text_color(rgb(0xffffff))
                            .text_xl(),
                    )
            })
            .collect::<Vec<_>>();
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(danmaku::layer(move |bounds, window| {
                    let at = |(x, y): (i32, i32)| {
                        let (cx, cy) = board.center(x, y);
                        bounds.origin + point(px(cx), px(cy - chest))
                    };
                    let targets: Vec<_> = spell.cells.iter().map(|c| at(*c)).collect();
                    let style = danmaku::style(spell.caster);
                    danmaku::volley(window, style, at(spell.from), &targets, tile_w * 0.6, t);
                }))
                .children(numbers)
                .into_any_element(),
        )
    }

    fn click(&mut self, board: &Board, position: Point<Pixels>, cx: &mut Context<Self>) {
        let cell = self.cell_under(board, position);
        let Some((world, cell)) = self.world.as_ref().zip(cell) else {
            return;
        };
        let turn = Turn::new(world, self.selected);
        let command = turn.command(cell);
        if let Some(command) = command {
            let from = turn.active.and_then(|e| e.pos).unwrap_or_default();
            let from = Coord {
                x: from.x,
                y: from.y,
            };
            self.casting = turn.armed.as_ref().map(|(_, card)| Casting {
                name: card.name.to_string(),
                cells: card
                    .aoe
                    .cells(
                        from,
                        Coord {
                            x: cell.0,
                            y: cell.1,
                        },
                        (board.width, board.height),
                    )
                    .into_iter()
                    .map(|c| (c.x, c.y))
                    .collect(),
            });
            let _ = self.cmd_tx.send(command);
            self.selected = None;
            cx.notify();
        }
    }

    /// The acting character, their hand and the End turn button.
    fn bottom_bar(&self, turn: &Turn) -> AnyElement {
        let bar = div()
            .h(px(HAND_H))
            .px_4()
            .py_2()
            .flex()
            .flex_row()
            .justify_between()
            .gap_4()
            .bg(rgba(NIGHT << 8 | 0xe0))
            .border_t_1()
            .border_color(rgb(LINE));
        let Some(e) = turn.active else {
            return bar.into_any_element();
        };
        let stat = |label: &str, value: String, color: u32| {
            div()
                .flex()
                .flex_row()
                .gap_2()
                .text_sm()
                .child(
                    div()
                        .min_w(px(24.0))
                        .text_color(rgb(MUTED))
                        .child(label.to_string()),
                )
                .child(div().text_color(rgb(color)).child(value))
        };
        let hand = turn
            .hand
            .iter()
            .enumerate()
            .map(|(i, card)| self.card(i, card, e));
        let graze =
            (e.graze > 0).then(|| stat("Graze", format!("+{} AP next turn", e.graze), GOLD));
        let can_end = turn.mine && !self.is_ending_turn();
        let this = self.this.clone();
        bar.child(
            div()
                .w(px(240.0))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(figure(e, 72.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(theme::title(character_name(e.class)).text_xl())
                        .child(stat("HP", format!("{} / {}", e.hp, e.max_hp), TEXT))
                        .child(stat("AP", e.ap.to_string(), GOLD))
                        .child(stat("MP", e.mp.to_string(), ALLY))
                        .children(graze),
                ),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_row()
                .justify_center()
                .gap_2()
                .children(hand),
        )
        .child(
            div()
                .w(px(240.0))
                .flex()
                .items_center()
                .justify_end()
                .child(
                    if can_end {
                        theme::primary("end-turn", "End turn")
                    } else {
                        theme::primary_disabled("end-turn", "End turn")
                    }
                    .on_click(move |_, _, cx| {
                        if let Some(this) = this.as_ref().filter(|_| can_end) {
                            let _ = this.update(cx, |b, cx| b.end_turn(cx));
                        }
                    }),
                ),
        )
        .into_any_element()
    }

    fn card(&self, i: usize, held: &HandCard, caster: &EntityState) -> AnyElement {
        let card = &held.card;
        let this = self.this.clone();
        let playable = held.playable(caster.ap);
        let timing = held.timing();
        let selected = self.selected == Some(i);
        let color = danmaku::style(caster.class).color;
        theme::spell_card(i, &card.name, card.ap_cost, &card.effect, color, selected)
            .w(px(184.0))
            .opacity(if playable { 1.0 } else { 0.5 })
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(effect_label(&card.effect)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::SUMI_SOFT))
                    .child(format!("range {}, {}", card.range, aoe_label(&card.aoe))),
            )
            .child(div().text_xs().font_weight(FontWeight::BOLD).child(timing))
            .on_click(move |_, _, cx| {
                if let Some(this) = &this {
                    let _ = this.update(cx, |b, cx| {
                        b.selected = (playable && b.selected != Some(i)).then_some(i);
                        cx.notify();
                    });
                }
            })
            .into_any_element()
    }

    /// Result of a finished battle with each character's totals.
    fn result(&self, world: &ProjectionWorld, outcome: Outcome) -> AnyElement {
        let (title, color, fallback) = match outcome {
            Outcome::Victory => ("Incident resolved", theme::VERMILION, "The battle is over."),
            Outcome::Defeat => ("Defeated", theme::SUMI_SOFT, "You retreat to the shrine."),
            Outcome::Draw => ("Draw", theme::SUMI, "Nobody is left standing."),
        };
        // The epilogue tells of a resolved incident, so only a win shows it.
        let story = self
            .scenario
            .as_deref()
            .filter(|_| outcome == Outcome::Victory)
            .and_then(hakurei_content::scenarios::scenario_story)
            .map_or(fallback, |(_, epilogue)| epilogue);
        let rows = world.entities.iter().map(|e| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .opacity(if e.alive { 1.0 } else { 0.5 })
                .child(figure(e, 30.0))
                .child(div().w(px(90.0)).child(character_name(e.class)))
                .child(
                    div()
                        .w(px(140.0))
                        .text_sm()
                        .child(format!("dealt {}", e.damage_dealt)),
                )
                .child(div().text_sm().child(format!("took {}", e.damage_taken)))
        });
        let leave_tx = self.leave_tx.clone();
        let again_tx = self.again_tx.clone();
        // The main action is the next duel, or going home when there is none.
        let label = "Return to the world";
        let leave = match outcome {
            Outcome::Defeat => theme::primary("return", label),
            _ => theme::secondary("return", label),
        };
        dialog(color)
            .child(theme::title(title).text_3xl().text_color(rgb(color)))
            .child(div().child(story))
            .children(rows)
            .child(leave.on_click(move |_, _, _| {
                let _ = leave_tx.send(());
            }))
            // A defeated player is back at the shrine, away from the encounter.
            .children((outcome != Outcome::Defeat).then(|| {
                theme::primary("fight-again", "Fight again").on_click(move |_, _, _| {
                    let _ = again_tx.send(());
                })
            }))
            .into_backdrop()
    }

    fn intro_dialog(&self, intro: &str) -> AnyElement {
        let this = self.this.clone();
        dialog(FOE)
            .child(
                div()
                    .text_lg()
                    .line_height(px(30.0))
                    .child(intro.to_string()),
            )
            .child(
                theme::primary("intro-fight", "Begin the duel").on_click(move |_, _, cx| {
                    if let Some(this) = &this {
                        let _ = this.update(cx, |b, cx| {
                            b.seen_intro = true;
                            cx.notify();
                        });
                    }
                }),
            )
            .into_backdrop()
    }
}

fn dialog(border: u32) -> gpui::Div {
    theme::paper()
        .border_color(rgb(border))
        .w(px(540.0))
        .p_8()
        .flex()
        .flex_col()
        .gap_3()
}

trait Backdrop {
    /// Centre over a dimmed screen that takes the clicks.
    fn into_backdrop(self) -> AnyElement;
}

impl Backdrop for gpui::Div {
    fn into_backdrop(self) -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(NIGHT << 8 | 0xb8))
            .flex()
            .items_center()
            .justify_center()
            .child(self)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::character::{CIRNO, MARISA, REIMU, REMILIA};

    fn unit(id: u32, class: u32, faction: u32, x: i32, y: i32) -> EntityState {
        EntityState {
            id,
            class,
            faction,
            pos: Some(hakurei_client::world::Coord { x, y }),
            hp: 100,
            max_hp: 100,
            ap: 7,
            mp: 3,
            alive: true,
            ..Default::default()
        }
    }

    fn world(entities: Vec<EntityState>) -> ProjectionWorld {
        ProjectionWorld {
            tick: 0,
            active_entity: 0,
            width: 10,
            height: 10,
            winner: None,
            entities,
            declared: Vec::new(),
            glyphs: Vec::new(),
            progression: None,
            server_version: String::new(),
        }
    }

    fn info(card: &Spellcard) -> SpellcardInfo {
        let (aoe, aoe_radius) = match card.aoe {
            AoeShape::Single => (0, 0),
            AoeShape::Cross => (1, 0),
            AoeShape::Radius(n) => (2, n),
            AoeShape::Beam(n) => (3, n),
        };
        let power = match card.effect {
            SpellEffect::Freeze => 0,
            SpellEffect::Damage(n)
            | SpellEffect::Drain(n)
            | SpellEffect::Push(n)
            | SpellEffect::Pull(n)
            | SpellEffect::Glyph { damage: n, .. } => n,
        };
        SpellcardInfo {
            ap_cost: card.ap_cost,
            range: card.range,
            effect: match card.effect {
                SpellEffect::Damage(_) => 0,
                SpellEffect::Freeze => 1,
                SpellEffect::Drain(_) => 2,
                SpellEffect::Push(_) => 3,
                SpellEffect::Pull(_) => 4,
                SpellEffect::Glyph { .. } => 5,
            },
            power,
            aoe,
            aoe_radius,
            name: card.name.to_string(),
            cooldown: card.cooldown,
            resting: 0,
            declared: card.declared,
        }
    }

    #[test]
    fn a_far_cell_is_walked_one_step_at_a_time_around_others() {
        let w = world(vec![unit(0, REIMU, 0, 0, 0), unit(1, MARISA, 1, 1, 1)]);
        let turn = Turn::new(&w, None);
        // (3,3) needs three diagonal steps through (1,1), which is taken.
        assert!(turn.command((3, 3)).is_none());
        let Some(Command::Move { path, .. }) = turn.command((3, 2)) else {
            panic!("(3,2) is three steps away");
        };
        assert_eq!(path.len(), 3);
        assert!(path.iter().all(|c| (c.x, c.y) != (1, 1)));
    }

    #[test]
    fn nothing_can_be_clicked_on_an_enemy_turn() {
        let w = world(vec![unit(0, CIRNO, 2, 5, 5), unit(1, REIMU, 0, 1, 1)]);
        let turn = Turn::new(&w, None);
        assert!(!turn.mine);
        assert!(turn.command((5, 6)).is_none());
    }

    #[test]
    fn an_armed_card_only_casts_within_its_range() {
        let mut reimu = unit(0, REIMU, 0, 0, 0);
        reimu.spellcards = vec![info(&spellcards_for_class(REIMU)[0])];
        let w = world(vec![reimu, unit(1, CIRNO, 2, 4, 4)]);
        let turn = Turn::new(&w, Some(0));
        assert!(matches!(
            turn.command((4, 4)),
            Some(Command::Cast { card_index: 0, .. })
        ));
        assert!(turn.command((5, 5)).is_none());
    }

    #[test]
    fn a_card_survives_the_wire() {
        for class in [REIMU, MARISA, CIRNO, REMILIA] {
            for card in spellcards_for_class(class) {
                assert_eq!(hand_card(class, &info(&card)), card);
            }
        }
    }

    #[test]
    fn an_opponents_spell_is_read_from_what_it_did() {
        let start = || {
            let mut cirno = unit(0, CIRNO, 2, 5, 5);
            cirno.spellcards = spellcards_for_class(CIRNO).iter().map(info).collect();
            world(vec![cirno, unit(1, REIMU, 0, 4, 5)])
        };
        let old = start();

        let mut frozen = start();
        frozen.entities[0].ap -= 3;
        frozen.entities[1].frozen = true;
        let spell = spell_between(&old, &frozen, None).expect("a cast");
        assert_eq!(spell.name.as_deref(), Some("Perfect Freeze"));
        assert_eq!((spell.cells, spell.hits), (vec![(4, 5)], vec![]));

        let mut hurt = start();
        hurt.entities[0].ap -= 3;
        hurt.entities[1].hp -= 8;
        let spell = spell_between(&old, &hurt, None).expect("a cast");
        assert_eq!(spell.name.as_deref(), Some("Icicle Fall"));
        assert_eq!(spell.hits, vec![((4, 5), 8)]);
    }

    #[test]
    fn an_announced_card_goes_off_at_its_casters_next_turn() {
        let start = || {
            let mut w = world(vec![unit(0, REIMU, 0, 4, 5), unit(1, REMILIA, 3, 5, 5)]);
            w.active_entity = 1;
            w
        };
        let announced = || {
            let mut w = start();
            w.declared = vec![DeclaredCard {
                caster: 1,
                card: Some(SpellcardInfo {
                    name: "Gungnir".into(),
                    ..Default::default()
                }),
                cells: vec![hakurei_client::world::Coord { x: 4, y: 5 }],
                guard: 12,
            }];
            w
        };
        let spell = spell_between(&start(), &announced(), None).expect("a declaration");
        assert_eq!(spell.name.as_deref(), Some("Gungnir"));
        assert!(spell.cells.is_empty(), "no bullets yet");

        let mut waiting = announced();
        waiting.active_entity = 0;
        let mut hurt = start();
        hurt.entities[0].hp -= 20;
        let spell = spell_between(&waiting, &hurt, None).expect("the card");
        assert_eq!(
            (spell.caster, spell.cells, spell.hits),
            (REMILIA, vec![(4, 5)], vec![((4, 5), 20)])
        );

        let mut broken = start();
        broken.active_entity = 0;
        assert!(spell_between(&waiting, &broken, None).is_none());
    }

    #[test]
    fn damage_nobody_paid_for_is_not_shown_as_a_spell() {
        let start = || world(vec![unit(0, CIRNO, 2, 5, 5), unit(1, REIMU, 0, 4, 5)]);
        let (old, mut hurt) = (start(), start());
        hurt.entities[1].hp -= 8;
        assert!(spell_between(&old, &hurt, None).is_none());
    }

    #[test]
    fn a_resting_card_says_how_long() {
        let mut marisa = unit(0, MARISA, 1, 0, 0);
        marisa.spellcards = spellcards_for_class(MARISA).iter().map(info).collect();
        marisa.spellcards[0].resting = 2;
        let w = world(vec![marisa, unit(1, CIRNO, 2, 4, 4)]);
        let turn = Turn::new(&w, None);
        assert!(!turn.hand[0].playable(7));
        assert_eq!(turn.hand[0].timing(), "resting, 2 turns left");
        assert!(turn.hand[1].playable(7));
        assert!(!turn.hand[1].playable(2), "too few action points");
    }

    #[test]
    fn a_foes_announced_card_is_what_the_banner_warns_about() {
        let mut w = world(vec![unit(0, MARISA, 1, 0, 0), unit(1, REMILIA, 3, 4, 4)]);
        let card = |caster, name: &str| hakurei_client::world::DeclaredCard {
            caster,
            card: Some(SpellcardInfo {
                name: name.into(),
                ..Default::default()
            }),
            cells: Vec::new(),
            guard: 12,
        };
        assert!(warning(&w).is_none());
        w.declared = vec![card(1, "Gungnir"), card(0, "Final Spark")];
        let (text, _) = warning(&w).expect("a warning");
        assert!(
            text.contains("Gungnir") && text.contains("12 damage"),
            "{text}"
        );
        w.declared.remove(0);
        assert!(warning(&w).expect("a note").0.contains("Final Spark"));
    }

    #[test]
    fn an_empty_board_without_a_winner_is_a_draw() {
        let mut units = vec![unit(0, REIMU, 0, 0, 0), unit(1, CIRNO, 2, 5, 5)];
        assert_eq!(outcome(None, &units), None);
        for u in &mut units {
            u.alive = false;
        }
        assert_eq!(outcome(None, &units), Some(Outcome::Draw));
        assert_eq!(outcome(Some(0), &units), Some(Outcome::Victory));
        assert_eq!(outcome(Some(2), &units), Some(Outcome::Defeat));
    }
}
