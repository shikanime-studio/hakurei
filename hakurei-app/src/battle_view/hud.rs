//! What lies around the board: turn order, the acting character with their
//! hand, whoever the player points at, the log, and the dialogs.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, relative, rgb, rgba,
};
use hakurei_client::world::EntityState;
use hakurei_core::world::Coord;
use hakurei_core::world::character::{
    SpellEffect, Spellcard, is_hostile, is_player_faction, spellcard_flavor,
};
use hakurei_core::world::grid::AoeShape;

use super::{
    BattleScreen, HandCard, Outcome, Spell, Turn, figure, friend, hand_card, hp_bar, outcome, turns,
};
use crate::char_select::character_name;
use crate::deck::{aoe_label, effect_label};
use crate::net::ProjectionWorld;
use crate::theme;
use crate::{art, danmaku};

/// Height kept for the turn order and the prompt, and for the hand.
pub fn top_h() -> f32 {
    theme::scaled(112.0)
}

pub fn hand_h() -> f32 {
    theme::scaled(146.0)
}

/// How long the declaration stays up; the volley inside it is shorter.
const DECLARATION: Duration = Duration::from_millis(1700);

/// Lines the log keeps.
const LOG_LINES: usize = 7;

/// Something that happened, in words, and the colour of whose side it concerns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    text: String,
    color: u32,
}

impl LogLine {
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Add lines to the end of the log and forget the oldest ones.
pub fn log(lines: &mut Vec<LogLine>, new: Vec<LogLine>) {
    lines.extend(new);
    lines.drain(..lines.len().saturating_sub(LOG_LINES));
}

/// What changed between two snapshots, in words. `spell` is the spell they show.
pub fn log_between(
    old: &ProjectionWorld,
    new: &ProjectionWorld,
    spell: Option<&Spell>,
) -> Vec<LogLine> {
    let mut lines = Vec::new();
    let mut say = |text: String, color| lines.push(LogLine { text, color });
    // Two of a kind stand on one board, so the acting one is found by its id.
    if let Some(spell) = spell {
        let who = &spell.who;
        let verb = if spell.cells.is_empty() {
            "declares"
        } else {
            "casts"
        };
        let card = spell.name.as_deref().unwrap_or("a spell card");
        say(format!("{who} {verb} {card}"), theme::ink());
    }
    for before in old.entities.iter().filter(|e| e.alive) {
        let Some(after) = new.entities.iter().find(|e| e.id == before.id) else {
            continue;
        };
        let (who, color) = (new.name_of(before), side_color(before));
        if after.hp < before.hp {
            let lost = before.hp - after.hp;
            if after.alive {
                say(format!("{who} loses {lost} HP"), color);
            } else {
                say(format!("{who} loses {lost} HP and is defeated"), color);
            }
        } else if after.hp > before.hp {
            say(format!("{who} recovers {} HP", after.hp - before.hp), color);
        }
        if after.frozen && !before.frozen {
            say(format!("{who} is frozen"), color);
        }
    }
    // A card that is gone before its caster's turn did not go off.
    let still = |id| new.declared.iter().any(|d| d.caster == id);
    let gone = old.declared.iter().filter(|d| !still(d.caster));
    for d in gone.filter(|d| d.caster != new.active_entity || d.caster == old.active_entity) {
        if let Some(card) = &d.card {
            say(format!("{} is broken", card.name), theme::ink());
        }
    }
    lines
}

/// What a card does to one unit in its cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forecast {
    pub cell: (i32, i32),
    pub text: String,
    /// It hits a unit of the caster's own side.
    pub friendly: bool,
}

/// What casting `card` on `cells` does to whoever stands there. Damage spares
/// only the caster; everything else spares their whole side.
pub fn forecast(
    world: &ProjectionWorld,
    caster: &EntityState,
    card: &Spellcard,
    cells: &[Coord],
) -> Vec<Forecast> {
    let hit = world
        .entities
        .iter()
        .filter(|e| e.alive && e.id != caster.id);
    hit.filter_map(|e| {
        let pos = e.pos?;
        cells.contains(&Coord::new(pos.x, pos.y)).then_some(())?;
        let foe = is_hostile(caster.faction, e.faction);
        let loss = |n: u32| match n >= e.hp {
            true => "Defeated".to_string(),
            false => format!("−{n} HP"),
        };
        let text = match card.effect {
            SpellEffect::Damage(n) => loss(n),
            SpellEffect::Drain(n) if foe => loss(n),
            SpellEffect::Freeze if foe && !e.frozen => "Frozen".into(),
            SpellEffect::Push(n) if foe => format!("Pushed {n}"),
            SpellEffect::Pull(n) if foe => format!("Pulled {n}"),
            _ => return None,
        };
        Some(Forecast {
            cell: (pos.x, pos.y),
            text,
            friendly: !foe,
        })
    })
    .collect()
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
pub fn warning(world: &ProjectionWorld) -> Option<(String, u32)> {
    if outcome(world.winner, &world.entities).is_some() {
        return None;
    }
    let d = world
        .declared
        .iter()
        .max_by_key(|d| !ours(world, d.caster))?;
    let caster = world.entities.iter().find(|e| e.id == d.caster)?;
    let (name, card) = (world.name_of(caster), &d.card.as_ref()?.name);
    Some(if is_player_faction(caster.faction) {
        (
            format!("{card} goes off when {name}'s next turn starts"),
            theme::ally(),
        )
    } else if d.guard == 0 {
        (
            format!("{name} answers with {card}! Leave the marked cells: damage cannot break it"),
            theme::sign(),
        )
    } else {
        (
            format!(
                "{name} declares {card}! Leave the marked cells, or deal {} damage to {name} to break it",
                d.guard
            ),
            theme::sign(),
        )
    })
}

/// What the party can still deal to a foe this round before she answers.
pub fn counter_note(e: &EntityState) -> Option<String> {
    (e.alive && e.counter_in > 0 && !is_player_faction(e.faction))
        .then(|| format!("Answers in {} HP", e.counter_in))
}

pub fn side_color(e: &EntityState) -> u32 {
    if is_player_faction(e.faction) {
        theme::ally()
    } else {
        theme::foe()
    }
}

/// Action or movement points: the number in its colour, and what it counts.
fn points(value: u32, label: &'static str, color: u32) -> impl IntoElement {
    div()
        .id(label)
        .role(gpui::Role::Label)
        .aria_value(format!("{value} {label}"))
        .flex()
        .items_baseline()
        .gap_1()
        .child(
            theme::named(value.to_string())
                .text_2xl()
                .line_height(theme::u(28.0))
                .text_color(rgb(color)),
        )
        .child(div().text_xs().text_color(rgb(theme::soft())).child(label))
}

impl BattleScreen {
    /// The strip that names a spell card as it is cast.
    pub(super) fn declaration(&self) -> Option<AnyElement> {
        let spell = self.spell.as_ref()?;
        let name = spell.name.as_ref()?;
        let age = spell.started.elapsed();
        if age >= DECLARATION {
            return None;
        }
        let t = age.as_secs_f32();
        let left = DECLARATION.as_secs_f32() - t;
        let slide = match crate::diorama::is_still() {
            true => 0.0,
            false => (1.0 - t / 0.22).max(0.0).powi(2),
        };
        let style = danmaku::style(spell.caster);
        Some(
            div()
                .absolute()
                .top(px(top_h() + 14.0))
                .right(px(24.0 - slide * 140.0))
                .opacity(((1.0 - slide) * (left / 0.25)).clamp(0.0, 1.0))
                .flex()
                .items_end()
                .children(
                    art::class_figure(spell.caster, 120.0)
                        .map(|f| gpui::img(f).w(theme::u(90.0)).h(theme::u(120.0))),
                )
                .child(
                    theme::panel_of(style.color)
                        .px_5()
                        .py_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(theme::soft()))
                                .child(format!("{} declares", spell.who)),
                        )
                        .child(theme::title(name.clone()).text_2xl()),
                )
                .into_any_element(),
        )
    }

    /// Turn order and one line that says what to do now.
    pub(super) fn top_bar(
        &self,
        world: &ProjectionWorld,
        turn: &Turn,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let strip = world.entities.iter().map(|e| {
            let active = e.alive && e.id == world.active_entity;
            let pointed = self.pointed_at(world).is_some_and(|p| p.id == e.id);
            let id = e.id;
            div()
                .id(("turn", id as usize))
                .role(gpui::Role::Image)
                .aria_label(format!("{}, {} of {} HP", world.name_of(e), e.hp, e.max_hp))
                .occlude()
                .w(px(if active { 74.0 } else { 58.0 }))
                .pt_1()
                .pb(theme::u(5.0))
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .border_2()
                .border_b_4()
                .border_color(rgb(match (active, pointed) {
                    (true, _) => theme::accent(),
                    (_, true) => theme::ink(),
                    _ => theme::line(),
                }))
                .bg(rgba(theme::sheet() << 8 | 0xf2))
                .opacity(if e.alive { 1.0 } else { 0.35 })
                .child(figure(e, if active { 38.0 } else { 30.0 }))
                .child(hp_bar(e, if active { 66.0 } else { 52.0 }, 7.0))
                .on_hover(cx.listener(move |b, over: &bool, _, cx| {
                    match over {
                        true => b.hover_unit = Some(id),
                        false if b.hover_unit == Some(id) => b.hover_unit = None,
                        false => {}
                    }
                    cx.notify();
                }))
        });
        let answers = world.entities.iter().filter_map(|e| {
            let note = counter_note(e)?;
            let name = world.name_of(e);
            Some(
                div()
                    .ml_2()
                    .px_3()
                    .py_1()
                    .bg(rgba(theme::sheet() << 8 | 0xf2))
                    .text_xs()
                    .child(theme::title(name).text_sm())
                    .child(div().text_color(rgb(theme::accent())).child(note)),
            )
        });
        let prompt = match (turn.active, turn.mine, &turn.armed) {
            _ if outcome(world.winner, &world.entities).is_some() => String::new(),
            _ if world.waiting && world.ranked => "Looking for an opponent".into(),
            _ if world.waiting && world.sparring => match self.asking() {
                Some(name) => format!("{name} can still accept your duel"),
                None => String::new(),
            },
            _ if world.waiting => "Your group can still join this duel".into(),
            (Some(e), true, _) if e.frozen => {
                format!("{} is frozen. End the turn.", character_name(e.class))
            }
            (Some(_), true, Some((i, card))) if self.selected == Some(*i) => {
                format!(
                    "{}: choose a framed cell to cast, Esc to put it back",
                    card.name
                )
            }
            (Some(e), true, _) => format!(
                "{}'s turn: choose a cell with a dot to move, or pick a card",
                character_name(e.class)
            ),
            (Some(e), false, _) => match friend(e, self.me) {
                Some(name) if world.sparring => format!("{name} is acting…"),
                Some(name) => format!("{name} plays {}…", character_name(e.class)),
                None => format!("{} is acting…", character_name(e.class)),
            },
            (None, ..) => String::new(),
        };
        let left = world.ends_at.map(|end| end.duration_since(Instant::now()));
        let prompt = match left {
            Some(left) if !prompt.is_empty() => format!("{prompt} ({} s)", left.as_secs()),
            _ => prompt,
        };
        div()
            .h(px(top_h()))
            .pt_2()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_1()
                    .children(strip)
                    .children(answers),
            )
            .child({
                let line = div().px_4().py_1().text_sm();
                match warning(world).filter(|_| self.selected.is_none()) {
                    Some((text, color)) => line
                        .bg(rgb(color))
                        .text_color(rgb(theme::sheet()))
                        .font_weight(FontWeight::BOLD)
                        .child(text),
                    None => line
                        .bg(rgba(theme::sheet() << 8 | 0xf2))
                        .opacity(if prompt.is_empty() { 0.0 } else { 1.0 })
                        .child(prompt),
                }
            })
            .into_any_element()
    }

    /// The unit under the mouse, on the board or in the turn order.
    pub(super) fn pointed_at<'a>(&self, world: &'a ProjectionWorld) -> Option<&'a EntityState> {
        let on_board = |e: &&EntityState| {
            e.alive && self.hover.is_some() && e.pos.map(|p| (p.x, p.y)) == self.hover
        };
        match self.hover_unit {
            Some(id) => world.entities.iter().find(|e| e.id == id),
            None => world.entities.iter().find(on_board),
        }
    }

    /// Everything known about the unit the player points at. Both sides see
    /// each other's cards: that is the rule of a duel.
    pub(super) fn unit_info(&self, world: &ProjectionWorld) -> Option<AnyElement> {
        let e = self.pointed_at(world)?;
        let ours = is_player_faction(e.faction);
        let color = danmaku::style(e.class).color;
        let note = |text: String, color: u32| div().text_xs().text_color(rgb(color)).child(text);
        let declared = world.declared.iter().find(|d| d.caster == e.id);
        let declared = declared.and_then(|d| Some((d.card.as_ref()?.name.clone(), d.guard)));
        let cards = e.spellcards.iter().map(|info| {
            let card = hand_card(e.class, info);
            let held = HandCard {
                card,
                resting: info.resting,
            };
            let card = &held.card;
            let timing = held.timing();
            let detail = format!("range {}, {}", card.range, aoe_label(&card.aoe));
            div()
                .flex()
                .gap_2()
                .opacity(if held.resting > 0 { 0.55 } else { 1.0 })
                .child(theme::cost(card.ap_cost))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(theme::title(card.name.to_string()).text_sm())
                        .child(div().text_xs().child(effect_label(&card.effect)))
                        .child(note(detail, theme::soft()))
                        .children((!timing.is_empty()).then(|| note(timing, theme::soft()))),
                )
        });
        Some(
            theme::panel_of(color)
                .absolute()
                .right_4()
                .bottom(px(hand_h() + 12.0))
                .w(theme::u(252.0))
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .child(theme::title(character_name(e.class)).text_lg())
                        .child(note(
                            match friend(e, self.me) {
                                Some(name) => name.into(),
                                None if ours => "Your side".into(),
                                None => "Opponent".into(),
                            },
                            if ours { theme::ally() } else { theme::accent() },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(hp_bar(e, 130.0, 8.0))
                        .child(div().text_sm().child(format!("{} / {} HP", e.hp, e.max_hp))),
                )
                .children(
                    e.frozen
                        .then(|| note("Frozen: skips the next turn".into(), theme::ally())),
                )
                .children(
                    counter_note(e).map(|text| note(format!("{text} this round"), theme::sign())),
                )
                .children(declared.map(|(name, guard)| {
                    let text = if guard == 0 {
                        format!("Answers with {name}. Damage cannot break it.")
                    } else {
                        format!("Declared {name}. Breaks after {guard} more damage.")
                    };
                    note(text, theme::sign())
                }))
                .children(cards)
                .into_any_element(),
        )
    }

    /// The last things that happened.
    pub(super) fn log_panel(&self) -> Option<AnyElement> {
        let newest = self.log.len().checked_sub(1)?;
        let lines = self.log.iter().enumerate().map(|(i, line)| {
            div()
                .flex()
                .gap_2()
                .opacity(1.0 - (newest - i) as f32 * 0.1)
                .child(
                    div()
                        .flex_none()
                        .mt(theme::u(4.0))
                        .w(theme::u(3.0))
                        .h(theme::u(12.0))
                        .bg(rgb(line.color)),
                )
                .child(div().flex_1().min_w_0().child(line.text.clone()))
        });
        Some(
            theme::quiet()
                .absolute()
                .left_4()
                .top(theme::u(68.0))
                .w(theme::u(236.0))
                .p_2()
                .text_xs()
                .line_height(theme::u(18.0))
                .children(lines)
                .into_any_element(),
        )
    }

    /// The acting character, their hand and the End turn button.
    pub(super) fn bottom_bar(&self, turn: &Turn, cx: &mut Context<Self>) -> AnyElement {
        let bar = div()
            .h(px(hand_h()))
            .pb_3()
            .flex()
            .justify_center()
            .items_end();
        let Some(e) = turn.active else {
            return bar.into_any_element();
        };
        let hand = turn.hand.iter().enumerate();
        let hand: Vec<_> = hand.map(|(i, card)| self.card(i, card, e, cx)).collect();
        let can_end = turn.mine && !self.is_ending_turn();
        let waiting = self.world.as_ref().is_some_and(|w| w.waiting);
        let looking = self.looking();
        let asking = looking || self.asking().is_some();
        let who = div()
            .flex()
            .items_center()
            .gap_3()
            .child(figure(e, 66.0))
            .child(
                div()
                    .w(theme::u(150.0))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(theme::title(character_name(e.class)).text_lg())
                    .child(hp_bar(e, 150.0, 10.0))
                    .child(div().text_xs().child(format!("{} / {} HP", e.hp, e.max_hp)))
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .child(points(e.ap, "AP", theme::accent()))
                            .child(points(e.mp, "MP", theme::ally())),
                    )
                    .children((e.graze > 0).then(|| {
                        div()
                            .text_xs()
                            .text_color(rgb(theme::accent()))
                            .child(format!("Graze: +{} AP next turn", e.graze))
                    })),
            );
        let end = div()
            .w(theme::u(132.0))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                if looking {
                    theme::primary("end-turn", "Stop looking")
                } else if asking {
                    theme::primary("end-turn", "Stop asking")
                } else if waiting {
                    theme::primary("end-turn", "Start now")
                } else if can_end {
                    theme::primary("end-turn", "End turn")
                } else {
                    theme::primary_disabled("end-turn", "End turn")
                }
                .w_full()
                .px_2()
                .on_click(cx.listener(move |b, _, _, cx| {
                    if asking {
                        let _ = b.leave_tx.send(());
                    } else if waiting {
                        b.begin();
                    } else if can_end {
                        b.end_turn(cx);
                    }
                })),
            )
            .children((!asking).then(|| theme::keycap("Space")));
        bar.child(
            theme::quiet()
                .occlude()
                .flex()
                .items_center()
                .gap_5()
                .px_4()
                .py_2()
                .child(who)
                .children((!hand.is_empty()).then(|| div().flex().gap_2().children(hand)))
                .child(end),
        )
        .into_any_element()
    }

    fn card(
        &self,
        i: usize,
        held: &HandCard,
        caster: &EntityState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let card = &held.card;
        let playable = held.playable(caster.ap);
        let timing = held.timing();
        let selected = self.selected == Some(i);
        let color = danmaku::style(caster.class).color;
        let details = (self.hover_card == Some(i)).then(|| card_details(held, caster.ap));
        div()
            .relative()
            .children(details)
            .child(
                theme::spell_card(i, &card.name, card.ap_cost, &card.effect, color, selected)
                    .w(theme::u(172.0))
                    .aria_label(format!(
                        "{}, {} AP, {}, range {}, {}. {timing}",
                        card.name,
                        card.ap_cost,
                        effect_label(&card.effect),
                        card.range,
                        aoe_label(&card.aoe)
                    ))
                    .min_h(theme::u(108.0))
                    .p_2()
                    .gap_0()
                    .when(!playable, |s| {
                        s.bg(rgb(theme::mist()))
                            .aria_description("Not possible now")
                    })
                    .child(
                        div()
                            .mt_1()
                            .text_sm()
                            .line_height(theme::u(18.0))
                            .font_weight(FontWeight::BOLD)
                            .child(effect_label(&card.effect)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::soft()))
                            .child(format!("range {}", card.range)),
                    )
                    .child(div().text_xs().font_weight(FontWeight::BOLD).child(timing))
                    .on_hover(cx.listener(move |b, over: &bool, _, cx| {
                        match over {
                            true => b.hover_card = Some(i),
                            false if b.hover_card == Some(i) => b.hover_card = None,
                            false => {}
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |b, _, _, cx| b.pick(i, cx))),
            )
            // Beside the card and not in it, or the card's border crosses it.
            .child(
                div()
                    .absolute()
                    .top(theme::u(-8.0))
                    .right(theme::u(-4.0))
                    .child(theme::keycap((i + 1).to_string())),
            )
            .into_any_element()
    }

    /// Result of a finished battle with each character's totals.
    pub(super) fn result(&self, world: &ProjectionWorld, outcome: Outcome) -> AnyElement {
        let (title, color, fallback) = match outcome {
            Outcome::Victory if world.ranked => (
                "You win",
                theme::accent(),
                "The tengu take notes. Your rating is in the chat and behind the R key.",
            ),
            Outcome::Defeat if world.ranked => (
                "You lose",
                theme::soft(),
                "Only your rating was hurt. You stay where you are.",
            ),
            Outcome::Victory if world.sparring => (
                "You win",
                theme::accent(),
                "A good duel. Nobody lost anything by it.",
            ),
            Outcome::Defeat if world.sparring => (
                "You lose",
                theme::soft(),
                "It was only practice, so you stay where you are.",
            ),
            Outcome::Victory => ("Incident resolved", theme::accent(), "The battle is over."),
            Outcome::Defeat => ("Defeated", theme::soft(), "You retreat to the shrine."),
            Outcome::Draw => ("Draw", theme::ink(), "Nobody is left standing."),
        };
        // The epilogue tells of a resolved incident, so only a win shows it.
        let story = self
            .scenario
            .as_deref()
            .filter(|_| outcome == Outcome::Victory && !world.sparring)
            .and_then(hakurei_content::scenarios::scenario_story)
            .map_or(fallback, |(_, epilogue)| epilogue);
        let rows = world.entities.iter().map(|e| {
            div()
                .id(("total", e.id as usize))
                .role(gpui::Role::Label)
                .aria_value(format!(
                    "{}: dealt {}, took {}",
                    world.name_of(e),
                    e.damage_dealt,
                    e.damage_taken
                ))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .opacity(if e.alive { 1.0 } else { 0.5 })
                        .child(figure(e, 30.0)),
                )
                .child(div().w(theme::u(90.0)).child(world.name_of(e)))
                .child(
                    div()
                        .w(theme::u(140.0))
                        .text_sm()
                        .child(format!("dealt {}", e.damage_dealt)),
                )
                .child(div().text_sm().child(format!("took {}", e.damage_taken)))
        });
        let leave_tx = self.leave_tx.clone();
        let again_tx = self.again_tx.clone();
        let leave = theme::primary("return", "Return to the world");
        dialog(color)
            .child(theme::title(title).text_3xl().text_color(rgb(color)))
            .child(div().child(theme::words(story)))
            .children(rows)
            .children(self.reward.map(|(xp, level)| {
                let text = match level {
                    Some(level) => format!("+{xp} XP. You are level {level} now!"),
                    None => format!("+{xp} XP"),
                };
                theme::title(text)
                    .text_lg()
                    .text_color(rgb(theme::accent()))
            }))
            .child(leave.on_click(move |_, _, _| {
                let _ = leave_tx.send(());
            }))
            // A defeated player is back at the shrine, away from the encounter.
            .children((outcome != Outcome::Defeat && !world.sparring).then(|| {
                theme::secondary("fight-again", "Fight again").on_click(move |_, _, _| {
                    let _ = again_tx.send(());
                })
            }))
            .into_backdrop(title)
    }

    pub(super) fn intro_dialog(&self, intro: &str) -> AnyElement {
        let this = self.this.clone();
        dialog(theme::foe())
            .child(
                div()
                    .text_lg()
                    .line_height(theme::u(30.0))
                    .child(theme::words(intro.to_string())),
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
            .into_backdrop("The duel begins")
    }
}

/// The whole text of a card, above the hand while the mouse is on it.
fn card_details(held: &HandCard, ap: u32) -> AnyElement {
    let card = &held.card;
    let quote = spellcard_flavor(&card.name).map(|(_, quote)| quote);
    let line = |text: String| div().text_sm().child(text);
    let why_not = if held.resting > 0 {
        Some(format!("Resting: ready again in {}.", turns(held.resting)))
    } else if card.ap_cost > ap {
        Some(format!("Needs {} AP, you have {ap}.", card.ap_cost))
    } else {
        None
    };
    let friendly_fire =
        matches!(card.effect, SpellEffect::Damage(_)) && !matches!(card.aoe, AoeShape::Single);
    let mut rules = vec![
        format!("Reaches {} cells away.", card.range),
        format!("Hits: {}.", aoe_label(&card.aoe)),
    ];
    if friendly_fire {
        rules.push("Also hurts your own side.".into());
    }
    if card.declared {
        rules.push("Marks its cells now and goes off when your next turn starts.".into());
    }
    match card.cooldown {
        0 => {}
        1 => rules.push("Once per turn.".into()),
        n => rules.push(format!("Rests {} after use.", turns(n))),
    }
    div()
        .absolute()
        .bottom(relative(1.0))
        .left(theme::u(-44.0))
        .pb_4()
        .child(
            theme::panel_of(theme::accent())
                .w(theme::u(260.0))
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .child(theme::title(card.name.to_string()).text_lg())
                .child(line(effect_label(&card.effect)).font_weight(FontWeight::BOLD))
                .children(rules.into_iter().map(line))
                .children(quote.map(|quote| {
                    div()
                        .text_xs()
                        .text_color(rgb(theme::soft()))
                        .child(format!("“{quote}”"))
                }))
                .children(why_not.map(|text| line(text).text_color(rgb(theme::accent())))),
        )
        .into_any_element()
}

fn dialog(border: u32) -> gpui::Div {
    theme::panel_of(border)
        .w(theme::wide(540.0))
        .p_8()
        .flex()
        .flex_col()
        .gap_3()
}

trait Backdrop {
    /// Centre over a dimmed screen that takes the clicks.
    fn into_backdrop(self, name: &'static str) -> AnyElement;
}

impl Backdrop for gpui::Div {
    fn into_backdrop(self, name: &'static str) -> AnyElement {
        div()
            .id("over")
            .role(gpui::Role::Dialog)
            .aria_label(name)
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(theme::page() << 8 | 0xb8))
            .child(theme::scrolled("dialog", div().child(self)))
            .into_any_element()
    }
}
