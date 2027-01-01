//! The window with what the player carries and can make, and the trade they are
//! in.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px, rgb,
};
use hakurei_client::world::{Player, Stack, TradeView};
use hakurei_content::{Item, ItemKind, OFFERING, crafts, find_item, find_zone};
use tokio::sync::mpsc;

use crate::social_link::{SocialCommand, SocialUpdate};
use crate::theme;

/// How long the player looks at a new offer before they can agree, so that a
/// change does not slip under a click.
const LOOK: Duration = Duration::from_secs(2);

/// Item id to how many.
type Items = BTreeMap<String, u32>;

pub struct BagWindow {
    /// Not known until the server has told it.
    bag: Option<Items>,
    /// The region the player is in, where some things are made.
    zone: Option<&'static str>,
    trade: TradeView,
    /// What the player gives in the trade, also before the server knows.
    offer: Items,
    /// Offers that the server has not answered. Until then its view is older
    /// than the player's.
    unanswered: u32,
    /// When the other player last changed what they give.
    changed: Option<Instant>,
    /// While it is off, a trade can only be cancelled.
    pub trading_on: bool,
    /// While it is off, made things only lie in the bag.
    pub crafting_on: bool,
    commands: mpsc::UnboundedSender<SocialCommand>,
}

fn items(stacks: &[Stack]) -> Items {
    let item = |stack: &Stack| (stack.item.clone(), stack.count);
    stacks.iter().map(item).collect()
}

/// The items this client knows, in the order of the regions.
fn known(items: &Items) -> Vec<(&'static Item, u32)> {
    let count = |item: &'static Item| Some((item, *items.get(item.id)?));
    let all = hakurei_content::ITEMS.iter().filter_map(count);
    all.filter(|(_, count)| *count > 0).collect()
}

/// What the player has more of than before.
fn gained(before: &Items, after: &Items) -> Vec<String> {
    let more = |(id, count): (&String, &u32)| {
        let more = count.saturating_sub(before.get(id).copied().unwrap_or(0));
        let item = find_item(id).filter(|_| more > 0)?;
        Some(format!("You got {more} × {}.", item.name))
    };
    after.iter().filter_map(more).collect()
}

/// What the chat tells the player about their trade.
fn news(before: &TradeView, after: &TradeView) -> Vec<String> {
    let mut news = Vec::new();
    for player in &after.asking {
        if !before.asking.contains(player) {
            let name = &player.name;
            news.push(format!(
                "{name} wants to trade with you. Press B to answer."
            ));
        }
    }
    let number = |trade: &TradeView| trade.with.as_ref().map(|with| with.number);
    if number(before) != number(after) {
        if let Some(with) = &before.with {
            news.push(format!("The trade with {} is over.", with.name));
        }
        if let Some(with) = &after.with {
            news.push(format!("You are trading with {}.", with.name));
        }
    }
    news
}

impl BagWindow {
    pub fn new(commands: mpsc::UnboundedSender<SocialCommand>) -> Self {
        Self {
            bag: None,
            zone: None,
            trade: TradeView::default(),
            offer: Items::new(),
            unanswered: 0,
            changed: None,
            trading_on: true,
            crafting_on: true,
            commands,
        }
    }

    pub fn set_zone(&mut self, zone: Option<&'static str>, cx: &mut Context<Self>) {
        if self.zone != zone {
            self.zone = zone;
            cx.notify();
        }
    }

    /// What the player can take to a duel, and how many of each.
    pub fn helps(&self) -> Vec<(&'static Item, u32)> {
        let bag = self.bag.as_ref().filter(|_| self.crafting_on);
        let mut items = bag.map(known).unwrap_or_default();
        items.retain(|(item, _)| matches!(item.kind, ItemKind::Craft { .. }));
        items
    }

    pub fn is_trading(&self) -> bool {
        self.trade.with.is_some()
    }

    /// Take in what the server tells. Returns what the player should hear about.
    pub fn apply(&mut self, update: &SocialUpdate) -> Vec<String> {
        match update {
            SocialUpdate::Bag(bag) => {
                let bag = items(&bag.items);
                let news = self.bag.as_ref().map(|before| gained(before, &bag));
                self.bag = Some(bag);
                news.unwrap_or_default()
            }
            SocialUpdate::Trade(trade) => self.traded(trade),
            SocialUpdate::Offered(trade) => {
                self.unanswered = self.unanswered.saturating_sub(1);
                self.traded(trade)
            }
            SocialUpdate::OfferRefused(_) => {
                self.unanswered = self.unanswered.saturating_sub(1);
                if self.unanswered == 0 {
                    self.offer = items(&self.trade.own);
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn traded(&mut self, trade: &TradeView) -> Vec<String> {
        let news = news(&self.trade, trade);
        if self.trade.theirs != trade.theirs {
            self.changed = Some(Instant::now());
        }
        self.trade = trade.clone();
        if self.unanswered == 0 {
            self.offer = items(&trade.own);
        }
        news
    }

    /// Give one more of an item, or one less. Of money it is ten.
    fn change(&mut self, item: &'static str, more: bool, cx: &mut Context<Self>) {
        if !self.trading_on {
            return;
        }
        let has = self.bag.as_ref().and_then(|bag| bag.get(item)).copied();
        let step = if item == OFFERING { 10 } else { 1 };
        let count = self.offer.entry(item.into()).or_insert(0);
        *count = match more {
            true => (*count + step).min(has.unwrap_or(0)),
            false => count.saturating_sub(step),
        };
        self.offer.retain(|_, count| *count > 0);
        let stack = |(item, count): (&String, &u32)| Stack {
            item: item.clone(),
            count: *count,
        };
        let offer = self.offer.iter().map(stack).collect();
        self.unanswered += 1;
        let _ = self.commands.send(SocialCommand::OfferTrade(offer));
        cx.notify();
    }

    fn answer(&self, number: u64, accept: bool) {
        let answer = SocialCommand::AnswerTrade(number, accept);
        let _ = self.commands.send(answer);
    }

    /// Somebody who wants to trade.
    fn asking(&self, player: &Player, cx: &mut Context<Self>) -> AnyElement {
        let number = player.number;
        let accept = cx.listener(move |window, _, _, _| window.answer(number, true));
        let decline = cx.listener(move |window, _, _, _| window.answer(number, false));
        let id = number as usize;
        div()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .child(
                div()
                    .flex_1()
                    .child(format!("{} wants to trade", player.name)),
            )
            .children((self.trading_on && !self.is_trading()).then(|| {
                theme::primary(("trade", id), "Trade")
                    .px_3()
                    .py_1()
                    .on_click(accept)
            }))
            .child(
                theme::secondary(("no-trade", id), "Decline")
                    .px_3()
                    .py_1()
                    .on_click(decline),
            )
            .into_any_element()
    }

    fn trade(&self, with: &Player, cx: &mut Context<Self>) -> AnyElement {
        let settled = self.unanswered == 0;
        let agreed = settled && self.trade.agreed;
        let they_agreed = settled && self.trade.they_agreed;
        let side = |title: String, agreed: bool, stacks: Vec<AnyElement>| {
            let empty = stacks.is_empty().then(|| {
                div()
                    .text_sm()
                    .text_color(rgb(theme::soft()))
                    .child("Nothing")
            });
            div()
                .flex_1()
                .min_h(theme::u(110.0))
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .rounded_sm()
                .border_1()
                .border_color(rgb(if agreed {
                    theme::accent()
                } else {
                    theme::line()
                }))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(theme::title(title))
                        .children(agreed.then(|| {
                            div()
                                .text_sm()
                                .text_color(rgb(theme::accent()))
                                .child("agreed")
                        })),
                )
                .children(empty)
                .children(stacks)
        };
        let own = known(&self.offer).into_iter().map(|(item, count)| {
            let row = line(item, count).id(item.id);
            theme::pressable(row, gpui::Role::Button, format!("Take back {}", item.name))
                .hover(|s| s.bg(rgb(theme::mist())))
                .on_click(cx.listener(move |window, _, _, cx| window.change(item.id, false, cx)))
                .into_any_element()
        });
        let own = side("You give".into(), agreed, own.collect());
        let theirs = known(&items(&self.trade.theirs)).into_iter();
        let theirs = theirs.map(|(item, count)| line(item, count).into_any_element());
        let theirs = side(
            format!("{} gives", with.name),
            they_agreed,
            theirs.collect(),
        );
        let revision = self.trade.revision;
        let nothing = self.offer.is_empty() && self.trade.theirs.is_empty();
        let looking = self.changed.is_some_and(|at| at.elapsed() < LOOK);
        let agree = if self.trading_on && settled && !agreed && !nothing && !looking {
            theme::primary("agree", "Agree").on_click(cx.listener(move |window, _, _, _| {
                let _ = window.commands.send(SocialCommand::AgreeTrade(revision));
            }))
        } else {
            theme::primary_disabled("agree", if agreed { "Waiting" } else { "Agree" })
        };
        let cancel = theme::secondary("cancel-trade", "Cancel the trade").on_click(cx.listener(
            |window, _, _, _| {
                let _ = window.commands.send(SocialCommand::CancelTrade);
            },
        ));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().flex().gap_3().child(own).child(theirs))
            .child(div().text_sm().text_color(rgb(theme::soft())).child(
                match self.trading_on {
                    true => {
                        "Click an item in your bag to give one, and here to take it back. Any \
                         change takes back both agreements."
                    }
                    false => {
                        "Trading is switched off for now. Nothing changes hands until it is back."
                    }
                },
            ))
            .child(div().flex().gap_2().child(agree).child(cancel))
            .into_any_element()
    }

    /// Something the player could make, and what it takes.
    fn craft(&self, item: &'static Item, cx: &mut Context<Self>) -> AnyElement {
        let ItemKind::Craft { needs, .. } = item.kind else {
            return div().into_any_element();
        };
        let has = |id: &str| self.bag.as_ref().and_then(|bag| bag.get(id)).copied();
        let mut enough = true;
        let needs = needs.iter().map(|(id, count)| {
            let has = has(id).unwrap_or(0);
            enough &= has >= *count;
            let name = find_item(id).map_or(*id, |item| item.name);
            format!("{name} {has}/{count}")
        });
        let needs = needs.collect::<Vec<_>>().join(", ");
        let here = self.zone == Some(item.zone);
        let make = gpui::SharedString::from(format!("make-{}", item.id));
        let make = if !here {
            let place = find_zone(item.zone).map_or("", |zone| zone.name);
            div()
                .text_sm()
                .text_color(rgb(theme::soft()))
                .child(format!("Made in: {place}"))
                .into_any_element()
        } else if !enough {
            theme::primary_disabled(make, "Make")
                .px_3()
                .py_1()
                .into_any_element()
        } else {
            theme::primary(make, "Make")
                .px_3()
                .py_1()
                .on_click(cx.listener(|window, _, _, _| {
                    let _ = window.commands.send(SocialCommand::Craft(item.id.into()));
                }))
                .into_any_element()
        };
        div()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .child(seal(item))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(theme::title(item.name))
                    .child(div().text_xs().child(item.about))
                    .child(div().text_xs().text_color(rgb(theme::soft())).child(needs)),
            )
            .child(make)
            .into_any_element()
    }

    /// An item in the bag. During a trade, a click gives one.
    fn stack(&self, item: &'static Item, count: u32, cx: &mut Context<Self>) -> AnyElement {
        let place = match item.kind {
            ItemKind::Material => find_zone(item.zone).map_or("", |zone| zone.name),
            ItemKind::Craft { .. } => "For a duel",
            ItemKind::Money => "Money",
        };
        let given = self.offer.get(item.id).copied().unwrap_or(0);
        let left = count.saturating_sub(given);
        let row = div()
            .id(item.id)
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .gap_3()
            .rounded_xs()
            .child(seal(item))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(theme::title(item.name))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::soft()))
                            .child(item.about),
                    ),
            )
            .child(div().text_sm().text_color(rgb(theme::soft())).child(place))
            .child(
                theme::title(left.to_string())
                    .w(theme::u(40.0))
                    .text_right()
                    .text_color(rgb(theme::accent())),
            );
        if !self.is_trading() || left == 0 {
            return row.into_any_element();
        }
        row.cursor_pointer()
            .hover(|s| s.bg(rgb(theme::mist())))
            .on_click(cx.listener(move |window, _, _, cx| window.change(item.id, true, cx)))
            .into_any_element()
    }
}

/// The one character that stands for an item, as a stamp.
pub fn seal(item: &Item) -> gpui::Div {
    div()
        .size(theme::u(28.0))
        .flex_none()
        .rounded_xs()
        .bg(rgb(theme::sheet()))
        .text_color(rgb(theme::ink()))
        .flex()
        .items_center()
        .justify_center()
        .child(theme::title(item.sign))
}

pub fn line(item: &Item, count: u32) -> gpui::Div {
    div()
        .px_1()
        .flex()
        .items_center()
        .gap_2()
        .rounded_xs()
        .text_sm()
        .child(seal(item).size(theme::u(22.0)))
        .child(format!("{count} × {}", item.name))
}

impl Render for BagWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.changed.is_some_and(|at| at.elapsed() < LOOK) {
            window.request_animation_frame();
        }
        let mut asking = Vec::new();
        for player in &self.trade.asking {
            asking.push(self.asking(player, cx));
        }
        let with = self.trade.with.clone();
        let trade = with.map(|with| self.trade(&with, cx));
        let mut rows = Vec::new();
        for (item, count) in self.bag.as_ref().map(known).unwrap_or_default() {
            rows.push(self.stack(item, count, cx));
        }
        let empty = rows.is_empty().then(|| {
            let text = match self.bag {
                Some(_) => "Your bag is empty. Win duels to find offerings and the materials of each region.",
                None => "The server has not answered yet.",
            };
            div().px_2().text_color(rgb(theme::soft())).child(text)
        });
        let making = (self.crafting_on && !self.is_trading()).then(|| {
            let mut rows = Vec::new();
            for item in crafts() {
                rows.push(self.craft(item, cx));
            }
            div()
                .w(theme::u(380.0))
                .flex_none()
                .flex()
                .flex_col()
                .gap_3()
                .child(theme::title("Things to make"))
                .children(rows)
        });
        let trading = trade.is_some();
        let bag = div()
            .id("bag")
            .flex_1()
            .min_w_0()
            .max_h(px(if trading { 230.0 } else { 460.0 }))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .children(rows)
            .children(empty);
        div()
            .w(px(if making.is_some() { 900.0 } else { 560.0 }))
            .flex()
            .flex_col()
            .gap_4()
            .children(asking)
            .children(trade)
            .child(div().flex().gap_6().child(bag).children(making))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bag(stacks: &[(&str, u32)]) -> Items {
        let stack = |(item, count): &(&str, u32)| (item.to_string(), *count);
        stacks.iter().map(stack).collect()
    }

    #[test]
    fn the_player_hears_what_they_got() {
        let before = bag(&[("lake_ice", 3), ("green_bamboo", 2)]);
        let after = bag(&[("lake_ice", 1), ("green_bamboo", 4), ("newer_item", 1)]);
        assert_eq!(gained(&before, &after), ["You got 2 × Green bamboo."]);
        assert_eq!(known(&after).len(), 2, "skips what this client lacks");
    }

    #[test]
    fn the_player_hears_about_their_trade() {
        let ann = Player {
            number: 2,
            name: "Ann".into(),
        };
        let none = TradeView::default();
        let asked = TradeView {
            asking: vec![ann.clone()],
            ..Default::default()
        };
        let trading = TradeView {
            with: Some(ann),
            ..Default::default()
        };
        let wants = ["Ann wants to trade with you. Press B to answer."];
        assert_eq!(news(&none, &asked), wants);
        assert_eq!(news(&asked, &trading), ["You are trading with Ann."]);
        assert!(news(&trading, &trading).is_empty());
        assert_eq!(news(&trading, &none), ["The trade with Ann is over."]);
    }

    #[test]
    fn made_things_stay_in_the_bag_while_crafting_is_off() {
        let (commands, _sent) = mpsc::unbounded_channel();
        let mut window = BagWindow::new(commands);
        window.bag = Some(bag(&[("paper_ward", 1), ("lake_ice", 1)]));
        assert_eq!(window.helps().len(), 1);
        window.crafting_on = false;
        assert!(window.helps().is_empty());
    }

    #[test]
    fn a_late_answer_does_not_undo_a_click() {
        let (commands, _sent) = mpsc::unbounded_channel();
        let mut window = BagWindow::new(commands);
        window.offer = bag(&[("lake_ice", 2)]);
        window.unanswered = 2;
        let seen = |count| TradeView {
            own: vec![Stack {
                item: "lake_ice".into(),
                count,
            }],
            ..Default::default()
        };
        window.apply(&SocialUpdate::Offered(seen(1)));
        assert_eq!(window.offer, bag(&[("lake_ice", 2)]));
        window.apply(&SocialUpdate::Offered(seen(2)));
        assert_eq!(window.offer, bag(&[("lake_ice", 2)]));
        window.apply(&SocialUpdate::Trade(TradeView::default()));
        assert!(window.offer.is_empty());
    }
}
