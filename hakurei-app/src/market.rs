//! The window of the market: what others sell, and what the player sells.

use std::collections::BTreeMap;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
    px, rgb,
};
use hakurei_client::world::{Lot, LotState, MarketView, OwnLot, Stack, social_event::Event};
use hakurei_content::{
    ITEMS, Item, ItemKind, LOT_COUNT_MAX, LOT_PRICE_MAX, MARKET_DAYS, MARKET_ZONE, OFFERING,
    find_item, find_zone, market_fee,
};
use tokio::sync::mpsc;

use crate::bag::{line, seal};
use crate::friends::field;
use crate::social_link::{SocialCommand, SocialUpdate};
use crate::text_input::TextInput;
use crate::theme;

/// How often an open window looks for new lots. No event tells of them.
const LOOK_EVERY: Duration = Duration::from_secs(10);

pub struct MarketWindow {
    /// Not known until the server has told it.
    market: Option<MarketView>,
    /// Item id to how many the player has.
    bag: BTreeMap<String, u32>,
    zone: Option<&'static str>,
    /// The regions with a festival, which has a market too.
    festivals: Vec<&'static str>,
    /// The item whose lots the player looks at, and which they would sell.
    item: &'static Item,
    /// The lot whose "Buy" was pressed once. The list can move under a click, so
    /// it takes a second one.
    sure: Option<u64>,
    count: Entity<TextInput>,
    price: Entity<TextInput>,
    /// Whether the player sees the window.
    open: bool,
    /// While it is off, lots can only be taken back.
    pub market_on: bool,
    commands: mpsc::UnboundedSender<SocialCommand>,
}

/// The things that players sell.
fn goods() -> impl Iterator<Item = &'static Item> {
    ITEMS.iter().filter(|item| item.kind != ItemKind::Money)
}

/// What a lot holds, if this client knows the item.
fn holds(lot: &Lot) -> Option<(&'static Item, u32)> {
    let items = lot.items.as_ref()?;
    Some((find_item(&items.item)?, items.count))
}

/// What one piece of a lot costs, for comparing.
fn each(price: u32, count: u32) -> String {
    let each = f64::from(price) / f64::from(count.max(1));
    match each.fract() == 0.0 {
        true => format!("{each}"),
        false => format!("{each:.1}"),
    }
}

/// A number the player has written, if it is one of these.
fn number(text: &str, most: u32) -> Option<u32> {
    let number = text.trim().parse().ok()?;
    (1..=most).contains(&number).then_some(number)
}

/// Whether the player still has something to do with their lots.
fn is_unsettled(own: &OwnLot) -> bool {
    own.state() != LotState::Sold
}

impl MarketWindow {
    pub fn new(commands: mpsc::UnboundedSender<SocialCommand>, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |window, cx| {
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                let look = window.update(cx, |window: &mut Self, _| {
                    if window.open {
                        window.look();
                    }
                });
                if look.is_err() {
                    return;
                }
            }
        })
        .detach();
        let count = cx.new(|cx| TextInput::new("How many", 3, cx));
        let price = cx.new(|cx| TextInput::new("Price for all", 7, cx));
        for input in [&count, &price] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        Self {
            market: None,
            bag: BTreeMap::new(),
            zone: None,
            festivals: Vec::new(),
            item: goods().next().expect("there are goods"),
            sure: None,
            count,
            price,
            open: false,
            market_on: true,
            commands,
        }
    }

    fn look(&self) {
        let _ = self.commands.send(SocialCommand::ReadMarket);
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.sure = None;
        if open {
            self.look();
        }
    }

    pub fn set_zone(&mut self, zone: Option<&'static str>, cx: &mut Context<Self>) {
        self.zone = zone;
        cx.notify();
    }

    pub fn set_festivals(&mut self, zones: Vec<&'static str>, cx: &mut Context<Self>) {
        self.festivals = zones;
        cx.notify();
    }

    fn here(&self) -> bool {
        self.zone
            .is_some_and(|zone| zone == MARKET_ZONE || self.festivals.contains(&zone))
    }

    /// Whether some of the player's things wait on the market.
    pub fn holds_anything(&self) -> bool {
        let own = self.market.iter().flat_map(|market| &market.own);
        own.into_iter().any(is_unsettled)
    }

    pub fn apply(&mut self, update: &SocialUpdate, cx: &mut Context<Self>) {
        match update {
            SocialUpdate::Bag(bag) => {
                let stacks = bag.items.iter();
                self.bag = stacks.map(|s| (s.item.clone(), s.count)).collect();
            }
            SocialUpdate::Market(market) => {
                let there = |id: &u64| market.lots.iter().any(|lot| lot.id == *id);
                self.sure = self.sure.filter(there);
                self.market = Some(market.clone());
            }
            SocialUpdate::Listed => {
                for input in [&self.count, &self.price] {
                    input.update(cx, |input, cx| input.set_text("", cx));
                }
            }
            SocialUpdate::Event(event) if matches!(event.event, Some(Event::LotSold(_))) => {
                self.look();
            }
            _ => {}
        }
    }

    fn has(&self, item: &str) -> u32 {
        self.bag.get(item).copied().unwrap_or(0)
    }

    /// Whether the player can sell and buy.
    fn trades(&self) -> bool {
        self.here() && self.market_on
    }

    /// The lots of one item, the cheapest first.
    fn lots(&self, item: &'static Item) -> impl Iterator<Item = (&Lot, u32)> {
        let lots = self.market.iter().flat_map(|market| &market.lots);
        lots.filter_map(move |lot| {
            let (what, count) = holds(lot)?;
            (what == item).then_some((lot, count))
        })
    }

    /// An item in the list on the left.
    fn good(&self, item: &'static Item, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.item == item;
        let from = self.lots(item).next();
        let from = from.map(|(lot, count)| muted(format!("from {}", each(lot.price, count))));
        let has = Some(self.has(item.id)).filter(|has| *has > 0);
        let has = has.map(|has| has.to_string()).unwrap_or_default();
        theme::control(item.id, gpui::Role::RadioButton, item.name)
            .aria_toggled(theme::toggled(chosen))
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .gap_2()
            .when(chosen, |s| {
                s.bg(rgb(theme::mist())).child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(4.0))
                        .bg(rgb(theme::accent())),
                )
            })
            .hover(|s| s.bg(rgb(theme::mist())))
            .child(seal(item).size(theme::u(24.0)))
            .child(div().flex_1().min_w_0().text_sm().child(item.name))
            .children(from)
            .child(
                div()
                    .w(theme::u(28.0))
                    .text_right()
                    .text_sm()
                    .text_color(rgb(theme::accent()))
                    .child(has),
            )
            .on_click(cx.listener(move |window, _, _, cx| {
                window.item = item;
                window.sure = None;
                cx.notify();
            }))
            .into_any_element()
    }

    fn lot(&self, lot: &Lot, count: u32, cx: &mut Context<Self>) -> AnyElement {
        let (id, price) = (lot.id, lot.price);
        let sure = self.sure == Some(id);
        let key = ("buy", id as usize);
        let buy = match self.trades() && self.has(OFFERING) >= price {
            false => theme::primary_disabled(key, "Buy"),
            true => {
                let label = match sure {
                    true => format!("Pay {price}?"),
                    false => "Buy".into(),
                };
                theme::primary(key, label).on_click(cx.listener(move |window, _, _, cx| {
                    if window.sure == Some(id) {
                        window.sure = None;
                        let _ = window.commands.send(SocialCommand::BuyLot(id));
                    } else {
                        window.sure = Some(id);
                    }
                    cx.notify();
                }))
            }
        };
        div()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .child(line(self.item, count).flex_1())
            .child(muted(format!("{} each", each(price, count))))
            .child(
                theme::title(price.to_string())
                    .w(theme::u(70.0))
                    .text_right()
                    .text_color(rgb(theme::accent())),
            )
            .child(buy.px_3().py_1().w(theme::u(120.0)).text_center())
            .into_any_element()
    }

    /// Where the player offers some of the chosen item.
    fn selling(&self, cx: &mut Context<Self>) -> AnyElement {
        let has = self.has(self.item.id);
        let count = number(self.count.read(cx).text(), LOT_COUNT_MAX);
        let price = number(self.price.read(cx).text(), LOT_PRICE_MAX);
        let price = price.filter(|price| *price > market_fee(*price));
        let enough = count.is_some_and(|count| count <= has);
        let hint = match (count, price) {
            _ if has == 0 => format!("You have no {} to sell.", self.item.name.to_lowercase()),
            (Some(_), _) if !enough => format!("You have only {has}."),
            (Some(count), Some(price)) => format!(
                "{} each. You get {} when somebody buys it, and the market keeps {}.",
                each(price, count),
                price - market_fee(price),
                market_fee(price)
            ),
            _ => format!("You have {has}. The price is 2 or more, for all of them together."),
        };
        let sell = match (count, price) {
            (Some(count), Some(price)) if enough && self.trades() => theme::primary("sell", "Sell")
                .on_click(cx.listener(move |window, _, _, _| {
                    let items = Stack {
                        item: window.item.id.into(),
                        count,
                    };
                    let _ = window.commands.send(SocialCommand::SellLot(items, price));
                })),
            _ => theme::primary_disabled("sell", "Sell"),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(theme::title(format!(
                "Sell {}",
                self.item.name.to_lowercase()
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(field(&self.count).w(theme::u(110.0)))
                    .child(field(&self.price).flex_1())
                    .child(sell.px_4().py_1()),
            )
            .child(muted(hint))
            .into_any_element()
    }

    fn own_lot(&self, own: &OwnLot, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lot = own.lot.as_ref()?;
        let (item, count) = holds(lot)?;
        let (id, price) = (lot.id, lot.price);
        let state = match own.state() {
            LotState::Sold => format!("sold, you got {}", price - market_fee(price).min(price)),
            LotState::Expired => "nobody bought it".into(),
            _ => format!("for {price}"),
        };
        let back = is_unsettled(own).then(|| {
            theme::secondary(("back", id as usize), "Take back")
                .px_3()
                .py_1()
                .on_click(cx.listener(move |window, _, _, _| {
                    let _ = window.commands.send(SocialCommand::TakeLotBack(id));
                }))
        });
        let row = div()
            .px_2()
            .min_h(theme::u(30.0))
            .flex()
            .items_center()
            .gap_3()
            .child(line(item, count).flex_1())
            .child(muted(state))
            .children(back);
        Some(row.into_any_element())
    }
}

fn muted(text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .text_sm()
        .text_color(rgb(theme::soft()))
        .child(theme::words(text))
}

impl Render for MarketWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = Vec::new();
        for item in goods() {
            list.push(self.good(item, cx));
        }
        let mut lots = Vec::new();
        for (lot, count) in self.lots(self.item) {
            lots.push(self.lot(lot, count, cx));
        }
        let nothing = lots.is_empty().then(|| {
            muted(match self.market {
                Some(_) => "Nobody else sells this right now.",
                None => "The server has not answered yet.",
            })
        });
        let mut own = Vec::new();
        for lot in self.market.iter().flat_map(|market| &market.own) {
            own.extend(self.own_lot(lot, cx));
        }
        let own = (!own.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(theme::title("What you sell"))
                .child(
                    div()
                        .id("own-lots")
                        .max_h(theme::u(130.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(own),
                )
        });
        let places = std::iter::once(&MARKET_ZONE).chain(&self.festivals);
        let places: Vec<_> = places
            .filter_map(|zone| Some(find_zone(zone)?.name))
            .collect();
        let places = places.join(" or ");
        let how = match (self.market_on, self.here()) {
            (false, _) => {
                "The market is closed for now. You can still take back what you sell.".to_string()
            }
            (true, false) => {
                format!("You can look from anywhere. To buy or sell something, go here: {places}.")
            }
            (true, true) => {
                format!("A lot is bought as a whole, and waits {MARKET_DAYS} days for a buyer.")
            }
        };
        div()
            .w(theme::wide(900.0))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div().flex().justify_between().child(muted(how)).child(
                    div()
                        .text_color(rgb(theme::accent()))
                        .child(format!("You have {} offerings", self.has(OFFERING))),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(
                        div()
                            .id("goods")
                            .w(theme::u(290.0))
                            .flex_none()
                            .max_h(theme::u(470.0))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(list),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(theme::title(self.item.name))
                                    .child(muted(self.item.about))
                                    .children(nothing)
                                    .child(
                                        div()
                                            .id("lots")
                                            .max_h(theme::u(180.0))
                                            .overflow_y_scroll()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .children(lots),
                                    ),
                            )
                            .child(self.selling(cx))
                            .children(own),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_compare_by_the_piece() {
        assert_eq!(each(40, 5), "8");
        assert_eq!(each(10, 4), "2.5");
        assert_eq!(each(10, 3), "3.3");
    }

    #[test]
    fn only_sensible_numbers_count() {
        assert_eq!(number(" 12 ", 999), Some(12));
        for text in ["", "0", "1000", "-3", "2.5", "ten"] {
            assert_eq!(number(text, 999), None, "{text}");
        }
    }

    #[test]
    fn sold_lots_do_not_keep_the_window() {
        let own = |state: LotState| OwnLot {
            state: state.into(),
            lot: None,
        };
        assert!(!is_unsettled(&own(LotState::Sold)));
        assert!(is_unsettled(&own(LotState::Waiting)));
        assert!(is_unsettled(&own(LotState::Expired)));
    }
}
