//! gpui battle view: turn strip on top, isometric board in the middle, the
//! active character's hand at the bottom.
//!
//! Tiles and characters are gpui images; highlights are diamonds painted on
//! one canvas between them. Mouse input goes through `Board::cell_at`, because
//! the bounding boxes of neighbouring diamonds overlap.

mod hud;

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
use crate::danmaku::{self, VOLLEY};
use crate::diorama::Extent;
use crate::net::{Command, ProjectionWorld};
use crate::people::{self, Facing, Pose};
use crate::stances::Stances;
use crate::theme;
use hakurei_client::world::{DeclaredCard, EntityState, SpellcardInfo};
use hakurei_content::{Place, Zone};
use hakurei_core::world::Coord;
use hakurei_core::world::character::{
    SpellEffect, Spellcard, is_player_faction, spellcards_for_class,
};
use hakurei_core::world::grid::{AoeShape, chebyshev, pathfind, reachable_cells};
use hud::{LogLine, hand_h, log_between, side_color, top_h};

/// Cells an announced card will hit, and cells of lingering glyphs.
const DANGER: u32 = theme::SIGN;
const GLYPH_FOE: u32 = 0x9b3fd6a0;
const GLYPH_ALLY: u32 = 0x3fc9b8a0;

/// How long End turn stays disabled when no snapshot answers it.
const END_TURN_WAIT: Duration = Duration::from_secs(3);

/// How long End turn stays disabled in any case. The answer can arrive between
/// the clicks of a double click.
const END_TURN_SETTLE: Duration = Duration::from_millis(600);

pub struct BattleScreen {
    /// The player's own number, once the server has told it.
    me: Option<u64>,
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
    /// The unit the mouse is on in the turn order.
    hover_unit: Option<u32>,
    /// The hand card the mouse is on. The board shows how far it reaches.
    hover_card: Option<usize>,
    log: Vec<LogLine>,
    /// XP the battle brought, and the level reached with it.
    reward: Option<(u64, Option<u32>)>,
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
    /// Which unit casts it, of which class, and what it is called.
    unit: u32,
    caster: u32,
    who: String,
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
            unit: caster.id,
            caster: caster.class,
            who: new.name_of(caster),
            name,
            from: caster.pos.map(|p| (p.x, p.y))?,
            cells,
            hits,
        })
    };
    let card_name = |d: &DeclaredCard| d.card.as_ref().map(|c| c.name.clone());
    let by = |world: &ProjectionWorld, id| world.declared.iter().any(|d| d.caster == id);
    // A counter replaces the card its caster had announced.
    let known = |d: &DeclaredCard| {
        old.declared
            .iter()
            .any(|o| (o.caster, o.guard == 0) == (d.caster, d.guard == 0))
    };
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
    if let Some(d) = new.declared.iter().find(|d| !known(d)) {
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
            me: None,
            world: None,
            selected: None,
            intro: None,
            scenario: None,
            seen_intro: false,
            cmd_tx,
            again_tx,
            leave_tx,
            hover: None,
            hover_unit: None,
            hover_card: None,
            log: Vec::new(),
            reward: None,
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
        self.hover_unit = None;
        self.hover_card = None;
        self.log.clear();
        self.reward = None;
        self.ending_turn = None;
        self.notice = None;
        self.intro = hakurei_content::scenario_story(scenario).map(|(intro, _)| intro.into());
        self.scenario = Some(scenario.into());
        self.seen_intro = false;
    }

    /// Show a new server snapshot.
    pub fn set_world(&mut self, world: ProjectionWorld) {
        let world = world.seen_by(self.me);
        let turn_changed = self
            .world
            .as_ref()
            .is_none_or(|w| w.active_entity != world.active_entity);
        if turn_changed {
            self.selected = None;
            self.hover_card = None;
        }
        if let Some((_, answered)) = &mut self.ending_turn {
            *answered = true;
        }
        self.notice = None;
        let casting = self.casting.take();
        let mut turned = None;
        if let Some(old) = &self.world {
            let spell = spell_between(old, &world, casting);
            if let Some(spell) = &spell {
                turned = spell.target().map(|target| (spell.unit, target));
            }
            hud::log(&mut self.log, log_between(old, &world, spell.as_ref()));
            self.spell = spell.or(self.spell.take());
        }
        self.stances
            .see(self.world.as_ref(), &world, Instant::now());
        if let Some((caster, target)) = turned {
            self.stances.turn(caster, target);
        }
        self.world = Some(world);
    }

    pub fn set_me(&mut self, number: u64) {
        self.me = Some(number);
    }

    /// Who has not answered yet whether to spar with the player.
    pub fn asking(&self) -> Option<&str> {
        let world = self.world.as_ref().filter(|w| w.sparring && w.waiting)?;
        world.entities.iter().find_map(|e| friend(e, self.me))
    }

    /// Whether the player waits for somebody to play a ranked duel with.
    pub fn looking(&self) -> bool {
        self.world.as_ref().is_some_and(|w| w.ranked && w.waiting)
    }

    /// Whether this is a ranked duel.
    pub fn ranked(&self) -> bool {
        self.world.as_ref().is_some_and(|w| w.ranked)
    }

    /// Whether there is still something to give up.
    pub fn running(&self) -> bool {
        self.world
            .as_ref()
            .is_none_or(|w| outcome(w.winner, &w.entities).is_none())
    }

    /// The battle brought this much XP, and a new level.
    pub fn set_reward(&mut self, xp: u64, level: Option<u32>) {
        self.reward = Some((xp, level));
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

    /// Stop waiting for the group.
    fn begin(&self) {
        let _ = self.cmd_tx.send(Command::Begin);
    }

    /// Pick a card up, or put it back.
    fn pick(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(world) = &self.world else { return };
        let turn = Turn::new(world, None, self.me);
        let ap = turn.active.map_or(0, |e| e.ap);
        let playable = turn.hand.get(i).is_some_and(|card| card.playable(ap));
        self.selected = (playable && self.selected != Some(i)).then_some(i);
        cx.notify();
    }

    /// A key the player pressed. Returns whether it meant something here.
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.world.is_none() {
            return false;
        }
        if self.intro.is_some() && !self.seen_intro {
            if matches!(key, "space" | "enter" | "escape") {
                self.seen_intro = true;
                cx.notify();
                return true;
            }
            return false;
        }
        if !self.running() {
            let leave = matches!(key, "space" | "enter");
            if leave {
                let _ = self.leave_tx.send(());
            }
            return leave;
        }
        match key {
            "escape" if self.selected.is_some() => {
                self.selected = None;
                cx.notify();
            }
            "space" => {
                let world = self.world.as_ref();
                if world.is_some_and(|w| w.waiting) {
                    if self.asking().is_none() && !self.looking() {
                        self.begin();
                    }
                } else if world.is_some_and(|w| Turn::new(w, None, self.me).mine) {
                    self.end_turn(cx);
                }
            }
            "enter" => return self.choose(cx),
            _ if crate::shell::arrow(key).is_some() => {
                self.go(crate::shell::arrow(key).unwrap_or_default(), cx);
            }
            _ => match key.parse::<usize>() {
                Ok(n @ 1..=9) => self.pick(n - 1, cx),
                _ => return false,
            },
        }
        true
    }

    /// Go to the next cell on the board with an arrow key, from the acting
    /// character at first.
    fn go(&mut self, (x, y): (i32, i32), cx: &mut Context<Self>) {
        let Some(world) = &self.world else { return };
        let turn = world.entities.iter().find(|e| e.id == world.active_entity);
        let from = turn.and_then(|e| e.pos).map(|p| (p.x, p.y));
        let Some((at_x, at_y)) = self.hover.or(from) else {
            return;
        };
        let last = (world.width as i32 - 1, world.height as i32 - 1);
        self.hover = Some(((at_x + x).clamp(0, last.0), (at_y + y).clamp(0, last.1)));
        cx.notify();
    }

    /// Do what a click on the cell the player went to does. Returns whether
    /// that is anything.
    fn choose(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(cell) = self.hover else { return false };
        self.command_at(cell, cx)
    }

    /// Whether a dialogue lies over the board: the opening or the result.
    pub fn asks(&self) -> bool {
        self.world.is_some() && (!self.running() || (self.intro.is_some() && !self.seen_intro))
    }

    /// The state of the duel in words, for a screen reader.
    pub fn spoken(&self) -> String {
        let Some(world) = &self.world else {
            return "Entering the duel".into();
        };
        if let Some(outcome) = outcome(world.winner, &world.entities) {
            return match outcome {
                Outcome::Victory => "The duel is won",
                Outcome::Defeat => "The duel is lost",
                Outcome::Draw => "The duel ends in a draw",
            }
            .into();
        }
        // Nobody else stands on the board yet.
        if self.looking() {
            return "Looking for an opponent".into();
        }
        let turn = Turn::new(world, self.selected, self.me);
        let mut said = Vec::new();
        if let Some(cell) = self.hover {
            said.push(format!("Column {}, row {}", cell.0 + 1, cell.1 + 1));
            let here = |e: &&EntityState| e.alive && e.pos.map(|p| (p.x, p.y)) == Some(cell);
            if let Some(e) = world.entities.iter().find(here) {
                let side = match is_player_faction(e.faction) {
                    true => "your side",
                    false => "opponent",
                };
                said.push(format!(
                    "{}, {side}, {} of {} HP",
                    world.name_of(e),
                    e.hp,
                    e.max_hp
                ));
            }
            let marked = |d: &DeclaredCard| d.cells.iter().any(|c| (c.x, c.y) == cell);
            if world.declared.iter().any(marked) {
                said.push("a declared card will hit here".into());
            }
            if let Some(path) = turn.paths.get(&cell) {
                said.push(format!("Enter walks here for {} MP", path.len()));
            } else if turn.range.contains(&cell) {
                said.push("Enter casts here".into());
            }
        } else if let Some(e) = turn.active {
            said.push(match turn.mine {
                true => format!("Your turn: {} AP, {} MP, {} HP", e.ap, e.mp, e.hp),
                false => format!("{} is acting", world.name_of(e)),
            });
            said.extend(hud::warning(world).map(|(text, _)| text));
        }
        said.extend(
            turn.armed
                .as_ref()
                .map(|(_, card)| format!("{} in hand", card.name)),
        );
        said.extend(self.log.last().map(|line| line.text().to_string()));
        said.join(". ")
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

/// The name of the other player who commands this character.
fn friend(e: &EntityState, me: Option<u64>) -> Option<&str> {
    let player = e.player.as_ref()?;
    (player.number != me?).then_some(&player.name)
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
    /// `me` is the player's own number, if it is known.
    fn new(world: &'a ProjectionWorld, selected: Option<usize>, me: Option<u64>) -> Self {
        let bounds = (world.width as i32, world.height as i32);
        let active = world
            .entities
            .iter()
            .find(|e| e.alive && e.id == world.active_entity);
        let mine = active.is_some_and(|e| is_player_faction(e.faction) && friend(e, me).is_none())
            && !world.waiting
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

/// Who belongs to which side shows in the shape before the bar as well.
fn hp_bar(e: &EntityState, width: f32, height: f32) -> gpui::Div {
    let share = e.hp as f32 / e.max_hp.max(1) as f32;
    let mark = match is_player_faction(e.faction) {
        true => theme::Mark::Disc,
        false => theme::Mark::Diamond,
    };
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .w(px(width))
        .child(theme::mark(mark, side_color(e), 12.0))
        .child(
            theme::bar(share, side_color(e))
                .h(px(height))
                .border_color(rgb(theme::NIGHT))
                .bg(rgb(0xffffff)),
        )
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

/// Somebody on the board, `unit` logical pixels for each map unit.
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
    let extent = Extent::from((people::WIDE as f32, people::HIGH as f32)).scaled(people::SCALE);
    let (all_wide, all_high) = extent.whole();
    let size = (all_wide * unit, all_high * unit);
    let foot = people::BELOW as f32 * people::SCALE;
    let below = (foot + extent.pad) * unit;
    let shadow = crate::diorama::glow_of(crate::diorama::SHADOW);
    let cast = crate::diorama::cast(&image, extent, foot);
    div()
        .relative()
        .w(px(wide))
        .h(px(high))
        .children(shadow.map(|image| {
            gpui::img(image)
                .absolute()
                .left(px(wide * 0.5 - 14.0 * unit))
                .top(px(high - 7.0 * unit))
                .w(px(32.0 * unit))
                .h(px(14.0 * unit))
                .object_fit(gpui::ObjectFit::Fill)
        }))
        .children(cast.map(|(image, corner, size)| {
            gpui::img(image)
                .absolute()
                .left(px(wide * 0.5 + corner.0 * unit))
                .top(px(high + corner.1 * unit))
                .w(px(size.0 * unit))
                .h(px(size.1 * unit))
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
fn diamond(board: &Board, origin: Point<Pixels>, cell: (i32, i32), inset: f32) -> Option<Path> {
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

/// The battlefield: thin lines on even ground, and light that falls on it.
fn paint_ground(
    window: &mut gpui::Window,
    board: &Board,
    origin: Point<Pixels>,
    zone: &'static str,
) {
    let mood = crate::diorama::mood(zone);
    let (wide, high) = board.size();
    let (left, top) = (f32::from(origin.x), f32::from(origin.y));
    crate::diorama::paint_at(
        window,
        crate::diorama::glow_of(mood.sun << 8 | 0x70),
        (left + wide * 0.44, top + high * 0.42),
        (wide * 1.2, high * 1.2),
    );
    for y in 0..board.height {
        for x in 0..board.width {
            // Every other cell is a little lighter, so that they can be counted.
            if (x + y) % 2 == 0
                && let Some(path) = diamond(board, origin, (x, y), 0.0)
            {
                window.paint_path(path, rgba(mood.sun << 8 | 0x12));
            }
        }
    }
    // The corner of a cell, from the upper corner of the board.
    let corner = |x: i32, y: i32| {
        let (cx, cy) = board.center(x, y);
        origin + point(px(cx), px(cy - board.tile_h() / 2.0))
    };
    let (last_x, last_y) = (board.width, board.height);
    let across = (0..=last_x).map(|x| (corner(x, 0), corner(x, last_y), x % last_x == 0));
    let down = (0..=last_y).map(|y| (corner(0, y), corner(last_x, y), y % last_y == 0));
    for (from, to, outer) in across.chain(down) {
        for (shift, color) in [(1.0, 0x0a0a_1a50), (0.0, 0xfff4_d838)] {
            let mut line = PathBuilder::stroke(px(if outer { 2.0 } else { 1.0 }));
            line.move_to(from + point(px(0.0), px(shift)));
            line.line_to(to + point(px(0.0), px(shift)));
            if let Ok(line) = line.build() {
                window.paint_path(line, rgba(color + if outer { 0x30 } else { 0 }));
            }
        }
    }
}

/// The outline of a cell, shrunk by `inset`, as wide as and in the colour of
/// `line`.
fn frame(
    board: &Board,
    origin: Point<Pixels>,
    cell: (i32, i32),
    inset: f32,
    line: (f32, u32),
    window: &mut gpui::Window,
) {
    let (cx, cy) = board.center(cell.0, cell.1);
    let (w, h) = (
        board.tile_w / 2.0 - inset,
        board.tile_h() / 2.0 - inset / 2.0,
    );
    let at = |dx: f32, dy: f32| origin + point(px(cx + dx), px(cy + dy));
    let mut path = PathBuilder::stroke(px(line.0));
    path.add_polygon(&[at(0.0, -h), at(w, 0.0), at(0.0, h), at(-w, 0.0)], true);
    if let Ok(path) = path.build() {
        window.paint_path(path, rgb(line.1));
    }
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
            window.paint_path(path, rgb(if i == 0 { 0xffa6da } else { DANGER }));
        }
    }
}

impl Render for BattleScreen {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(world) = &self.world else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(theme::page()))
                .text_color(rgb(theme::ink()))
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
        // A card shows its reach before it is picked up.
        let turn = Turn::new(world, self.selected.or(self.hover_card), self.me);
        let ended = outcome(world.winner, &world.entities);
        // The light and the air are never still.
        window.request_animation_frame();
        let view = window.viewport_size();
        let figure_room = 84.0;
        let board = Board::fit(
            world.width,
            world.height,
            f32::from(view.width) - 40.0,
            f32::from(view.height) - top_h() - hand_h() - figure_room - 16.0,
        );

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(theme::page()))
            .text_color(rgb(theme::ink()))
            .child(self.stage(board))
            .child(theme::shade(0.0, 0x30, 0x10))
            .child(self.top_bar(world, &turn, cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .items_end()
                    .pb_2()
                    .child(self.board(world, &turn, board)),
            )
            .children(self.log_panel())
            .children(self.unit_info(world))
            .child(self.bottom_bar(&turn, cx))
            .children(self.notice.clone().map(|text| {
                div()
                    .absolute()
                    .top(px(top_h()))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px_4()
                            .py_2()
                            .bg(rgb(theme::RED))
                            .text_color(rgb(0xffffff))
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
    /// Where on the map this battle is fought.
    fn place(&self) -> Option<(&'static Zone, &'static Place)> {
        hakurei_content::fight_place(self.scenario.as_deref()?)
    }

    /// The zone this battle is fought in.
    fn zone(&self) -> &'static str {
        self.place().map_or("forest_of_magic", |(zone, _)| zone.id)
    }

    /// The land around the board.
    fn stage(&self, board: Board) -> impl IntoElement + use<> {
        let middle = self
            .place()
            .map_or(hakurei_content::SHRINE_CELL, |(zone, p)| zone.cell(p.pos));
        let corner = self.board_origin.clone();
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                crate::zone_art::paint_stage(bounds, board, corner.get(), middle, window, cx);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn board(&self, world: &ProjectionWorld, turn: &Turn, board: Board) -> AnyElement {
        let (tile_w, tile_h) = (board.tile_w, board.tile_h());
        let zone = self.zone();
        let tiles = danmaku::layer(move |bounds, window| {
            paint_ground(window, &board, bounds.origin, zone);
        });

        // Highlights, bottom to top.
        let mut forecast = Vec::new();
        let mut marks: Vec<((i32, i32), u32)> = Vec::new();
        marks.extend(turn.paths.keys().map(|c| (*c, 0x3d86ff78)));
        marks.extend(turn.range.iter().map(|c| (*c, 0xe0303a78)));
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
                    if let Some(caster) = turn.active {
                        forecast = hud::forecast(world, caster, card, &cells);
                    }
                    marks.extend(cells.into_iter().map(|c| ((c.x, c.y), 0xff9a1fe8)));
                }
                _ => {
                    // The way the character will walk.
                    let steps = turn.paths.get(&hover).into_iter().flatten();
                    marks.extend(steps.map(|c| ((c.x, c.y), 0x8fc0ffa0)));
                    marks.push((hover, 0xffffff40));
                }
            }
        }
        // Whoever the player points at in the turn order.
        let pointed = world
            .entities
            .iter()
            .find(|e| Some(e.id) == self.hover_unit);
        if let Some(p) = pointed.filter(|e| e.alive).and_then(|e| e.pos) {
            marks.push(((p.x, p.y), 0xffffffff));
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
        // A dot where the character can walk and a frame where a card reaches:
        // the colours alone do not tell everybody.
        let steps: Vec<_> = turn.paths.keys().copied().collect();
        let reach: Vec<_> = turn.range.iter().copied().collect();
        let pointer = self.hover;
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
                for cell in steps {
                    if let Some(path) = diamond(&board, bounds.origin, cell, tile_w * 0.42) {
                        window.paint_path(path, rgb(0xffffff));
                    }
                }
                for cell in reach {
                    frame(
                        &board,
                        bounds.origin,
                        cell,
                        tile_w * 0.11,
                        (1.5, 0xffe3e0),
                        window,
                    );
                }
                if let Some(cell) = pointer {
                    frame(
                        &board,
                        bounds.origin,
                        cell,
                        1.0,
                        (5.0, theme::NIGHT),
                        window,
                    );
                    frame(&board, bounds.origin, cell, 1.0, (2.5, 0xffffff), window);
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
                .child(
                    div()
                        .px_1()
                        .bg(rgb(theme::NIGHT))
                        .text_color(rgb(0xffffff))
                        .child(text),
                )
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
        let figure_w = 46.0 * people::SCALE * unit;
        let figure_h = people::TALL as f32 * people::SCALE * unit;
        let figures = standing.into_iter().map(move |(e, at, pose)| {
            let (cx, cy) = board.middle(at);
            // The bar is close above whoever is small, too.
            let name = art::class_name(e.class);
            let head = name.map_or(0, |name| people::TALL.saturating_sub(people::tall(name)));
            let head = head as f32 * people::SCALE * unit;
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

        // What the card would do, above everybody it would hit.
        let forecast = forecast.into_iter().map(move |f| {
            let (cx, cy) = board.center(f.cell.0, f.cell.1);
            const WIDE: f32 = 120.0;
            div()
                .absolute()
                .left(px(cx - WIDE / 2.0))
                .top(px(cy + tile_h * 0.22 - figure_h - 38.0))
                .w(px(WIDE))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px_2()
                        .rounded_sm()
                        .bg(rgb(theme::sheet()))
                        .border_2()
                        .border_color(rgb(if f.friendly {
                            theme::ally()
                        } else {
                            theme::accent()
                        }))
                        .text_color(rgb(theme::ink()))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(match f.friendly {
                            true => format!("Ally: {}", f.text),
                            false => f.text,
                        }),
                )
        });

        let (this_move, this_click, this_left) =
            (self.this.clone(), self.this.clone(), self.this.clone());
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
            .children(forecast)
            .children(self.effects(board))
            .child(danmaku::layer(move |_, window| {
                // Not over the cards.
                let mut whole = window.viewport_size();
                whole.height -= px(hand_h());
                let whole = gpui::Bounds::new(Point::default(), whole);
                crate::diorama::motes(zone, whole, window);
            }))
            .on_hover(move |over, _, cx| {
                if let Some(this) = this_left.as_ref().filter(|_| !over) {
                    let _ = this.update(cx, |b, cx| {
                        b.hover = None;
                        cx.notify();
                    });
                }
            })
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
        let rise = if crate::diorama::is_still() {
            0.0
        } else {
            ((t - danmaku::FLIGHT) / 0.65).clamp(0.0, 1.0)
        };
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
                            .bg(rgb(theme::RED))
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
                    if !crate::diorama::is_still() {
                        danmaku::volley(window, style, at(spell.from), &targets, tile_w * 0.6, t);
                    }
                }))
                .children(numbers)
                .into_any_element(),
        )
    }

    fn click(&mut self, board: &Board, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(cell) = self.cell_under(board, position) {
            self.command_at(cell, cx);
        }
    }

    fn command_at(&mut self, cell: (i32, i32), cx: &mut Context<Self>) -> bool {
        let Some(world) = &self.world else {
            return false;
        };
        let size = (world.width as i32, world.height as i32);
        let turn = Turn::new(world, self.selected, self.me);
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
                        size,
                    )
                    .into_iter()
                    .map(|c| (c.x, c.y))
                    .collect(),
            });
            let _ = self.cmd_tx.send(command);
            self.selected = None;
            cx.notify();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::hud::{Forecast, counter_note, forecast, warning};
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
            waiting: false,
            sparring: false,
            ranked: false,
            called_off: false,
            ends_at: None,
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
        let turn = Turn::new(&w, None, None);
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
        let turn = Turn::new(&w, None, None);
        assert!(!turn.mine);
        assert!(turn.command((5, 6)).is_none());
    }

    #[test]
    fn an_armed_card_only_casts_within_its_range() {
        let mut reimu = unit(0, REIMU, 0, 0, 0);
        reimu.spellcards = vec![info(&spellcards_for_class(REIMU)[0])];
        let w = world(vec![reimu, unit(1, CIRNO, 2, 4, 4)]);
        let turn = Turn::new(&w, Some(0), None);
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
    fn who_was_asked_to_spar_sees_their_own_side_as_every_player_does() {
        let spar = || {
            let mut w = world(vec![unit(0, REIMU, 2, 4, 5), unit(1, REIMU, 0, 5, 5)]);
            for (e, number) in w.entities.iter_mut().zip(1..) {
                e.player = Some(hakurei_client::world::Player {
                    number,
                    name: format!("Player {number}"),
                });
            }
            w.sparring = true;
            w.winner = Some(2);
            w
        };
        let ends = |me| {
            let w = spar().seen_by(Some(me));
            (outcome(w.winner, &w.entities), w)
        };
        let (won, w) = ends(1);
        assert_eq!(won, Some(Outcome::Victory));
        assert!(
            is_player_faction(w.entities[0].faction) && !is_player_faction(w.entities[1].faction)
        );
        assert_eq!(ends(2).0, Some(Outcome::Defeat));
        assert_eq!(w.name_of(&w.entities[1]), "Player 2");
    }

    #[test]
    fn who_looks_for_a_ranked_duel_stands_alone() {
        let seen = |waiting| {
            let mut w = world(vec![unit(0, REIMU, 2, 4, 5), unit(1, REIMU, 0, 5, 5)]);
            w.entities[0].player = Some(hakurei_client::world::Player::default());
            w.active_entity = 1;
            (w.sparring, w.ranked, w.waiting) = (true, true, waiting);
            let w = w.seen_by(Some(0));
            (w.entities.len(), w.active_entity)
        };
        assert_eq!(seen(true), (1, 0));
        assert_eq!(seen(false), (2, 1));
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
        let turn = Turn::new(&w, None, None);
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
    fn a_counter_is_announced_before_and_after_it_is_declared() {
        let start = || {
            let mut remilia = unit(1, REMILIA, 3, 4, 4);
            remilia.counter_in = 12;
            world(vec![unit(0, MARISA, 1, 0, 0), remilia])
        };
        let declared = |name: &str, guard| {
            let mut w = start();
            w.declared = vec![DeclaredCard {
                caster: 1,
                card: Some(SpellcardInfo {
                    name: name.into(),
                    ..Default::default()
                }),
                cells: Vec::new(),
                guard,
            }];
            w
        };
        let note = |w: &ProjectionWorld| counter_note(&w.entities[1]);
        assert_eq!(note(&start()).as_deref(), Some("Answers in 12 HP"));

        let (gungnir, mut curse) = (declared("Gungnir", 12), declared("Curse", 0));
        curse.entities[1].counter_in = 0;
        assert_eq!(note(&curse), None);
        assert!(warning(&curse).unwrap().0.contains("cannot break"));
        let spell = spell_between(&gungnir, &curse, None).expect("the counter");
        assert_eq!(spell.name.as_deref(), Some("Curse"));
        assert!(spell_between(&curse, &curse, None).is_none());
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

    #[test]
    fn a_wide_card_warns_about_friends_it_would_hit() {
        let mut cirno = unit(2, CIRNO, 2, 5, 5);
        cirno.hp = 6;
        let w = world(vec![
            unit(0, REIMU, 0, 4, 4),
            unit(1, MARISA, 1, 4, 5),
            cirno,
        ]);
        let orb = &spellcards_for_class(REIMU)[1];
        let bounds = (10, 10);
        let cells = orb.aoe.cells(Coord::new(4, 4), Coord::new(5, 5), bounds);
        let seen = forecast(&w, &w.entities[0], orb, &cells);
        let said = |cell, text: &str, friendly| Forecast {
            cell,
            text: text.into(),
            friendly,
        };
        assert_eq!(
            seen,
            [said((4, 5), "−8 HP", true), said((5, 5), "Defeated", false)],
            "the caster is spared"
        );
        let push = &spellcards_for_class(REIMU)[3];
        assert_eq!(forecast(&w, &w.entities[0], push, &[Coord::new(4, 5)]), []);
    }

    #[test]
    fn the_log_tells_what_happened_and_forgets_the_oldest() {
        let old = world(vec![unit(0, CIRNO, 2, 5, 5), unit(1, REIMU, 0, 4, 5)]);
        let mut new = world(vec![unit(0, CIRNO, 2, 5, 5), unit(1, REIMU, 0, 4, 5)]);
        new.entities[1].hp = 0;
        new.entities[1].alive = false;
        let lines = log_between(&old, &new, None);
        let mut log = Vec::new();
        for _ in 0..20 {
            hud::log(&mut log, lines.clone());
        }
        assert_eq!(lines.len(), 1);
        assert!(log.len() < 20 && log.last() == lines.last());
    }

    #[test]
    fn a_friend_plays_their_own_character() {
        let mut reimu = unit(0, REIMU, 0, 1, 1);
        reimu.player = Some(hakurei_client::world::Player {
            number: 7,
            name: "Kosuzu".into(),
        });
        let mut world = world(vec![reimu, unit(1, CIRNO, 4, 5, 5)]);
        assert!(Turn::new(&world, None, Some(7)).mine);
        assert!(!Turn::new(&world, None, Some(8)).mine);
        assert_eq!(friend(&world.entities[0], Some(8)), Some("Kosuzu"));
        world.waiting = true;
        assert!(
            !Turn::new(&world, None, Some(7)).mine,
            "not before it starts"
        );
    }
}
