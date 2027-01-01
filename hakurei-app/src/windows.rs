//! The windows of the game, and the bar that opens them. A window lies over the
//! world without stopping it.
//!
//! To add one: a [`Window`], its line in [`BAR`], and its content in
//! `Shell::window_content`.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, px, relative, rgb, rgba,
};
use hakurei_client::world::Feature;
use hakurei_content::{chapters, steps};
use hakurei_core::progression::{
    kit_tier_for_level, milestone_budget_bonus, spell_point_allowance, xp_to_reach,
};
use hakurei_core::world::sim::kit_for_tier;

use crate::char_select::{ROSTER, character_name};
use crate::config::TextSize;
use crate::icons::Icon;
use crate::shell::{GivingUp, Screen, Shell};
use crate::{art, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Character,
    Cards,
    Bag,
    Market,
    Map,
    Journal,
    Friends,
    Guild,
    Help,
    Menu,
    /// About one player, whose menu opens it. It has no button in the bar.
    Report,
    /// The journal opens it, and N.
    Newspaper,
    /// The journal opens it, and V.
    Contests,
    /// The journal opens it, and R.
    Ranking,
}

/// A button of the bar.
pub struct Entry {
    pub window: Window,
    pub title: &'static str,
    /// As gpui names the key.
    pub key: &'static str,
    /// As the player reads it.
    pub cap: &'static str,
    pub icon: Icon,
}

const fn entry(
    window: Window,
    title: &'static str,
    key: &'static str,
    cap: &'static str,
    icon: Icon,
) -> Entry {
    Entry {
        window,
        title,
        key,
        cap,
        icon,
    }
}

/// The bar, from left to right.
pub const BAR: &[Entry] = &[
    entry(Window::Character, "Character", "c", "C", Icon::Person),
    entry(Window::Cards, "Spell cards", "k", "K", Icon::Cards),
    entry(Window::Bag, "Bag", "b", "B", Icon::Bag),
    entry(Window::Market, "Market", "t", "T", Icon::Market),
    entry(Window::Map, "Map", "m", "M", Icon::Map),
    entry(Window::Journal, "Journal", "j", "J", Icon::Book),
    entry(Window::Friends, "Friends", "o", "O", Icon::Friends),
    entry(Window::Guild, "Guild", "g", "G", Icon::Guild),
    entry(Window::Help, "Help", "h", "H", Icon::Help),
    entry(Window::Menu, "Menu", "escape", "Esc", Icon::Menu),
];

/// XP earned since the last level, and needed from there to the next one.
pub fn xp_in_level(xp: u64, level: u32) -> (u64, u64) {
    let (from, to) = (xp_to_reach(level), xp_to_reach(level + 1));
    (xp.saturating_sub(from), to - from)
}

/// How much of the way to the next level is done.
fn xp_bar(xp: u64, level: u32) -> gpui::Div {
    let (done, needed) = xp_in_level(xp, level);
    div()
        .w_full()
        .h(px(6.0))
        .rounded_full()
        .bg(rgb(0x0b0c0f))
        .child(
            div()
                .h_full()
                .w(relative((done as f32 / needed as f32).min(1.0)))
                .rounded_full()
                .bg(rgb(theme::GOLD)),
        )
}

fn xp_text(xp: u64, level: u32) -> String {
    let (done, needed) = xp_in_level(xp, level);
    format!("{done} / {needed} XP")
}

/// Which levels bring something, and what.
const MILESTONES: &[(u32, &str)] = &[
    (2, "The first spell point, and one more with every level"),
    (3, "A second spell card in the deck"),
    (5, "A third spell card, and 1 more action point"),
    (7, "1 more action point"),
    (9, "1 more action point, and 1 more step"),
];

const STEPS_TO_PLAY: &[(&str, &str)] = &[
    (
        "Walk",
        "Click the ground or a person. Click the map to walk far away.",
    ),
    (
        "Talk",
        "Press Enter to talk to everyone near. Click a player to whisper, or to invite them to \
         your group, your friends or your guild.",
    ),
    (
        "Challenge",
        "Walk up to somebody on a red cell, challenge them, and declare your spell cards. The \
         duel waits a minute for your group.",
    ),
    (
        "Move",
        "On your turn, click a blue cell to walk there. Each step costs one MP.",
    ),
    (
        "Cast",
        "Click a card or press its number, then click a red cell. Orange cells are the ones it \
         will hit. Point at anybody to see their cards.",
    ),
    (
        "Dodge",
        "Pink cells are about to be hit by a declared card. Leave them, or hurt the caster enough \
         to break the card. A boss also answers with a card nothing breaks when she loses the HP \
         shown beside the turn order in one round.",
    ),
    (
        "End turn",
        "Press Space. AP and MP come back on your next turn, so spend what is useful.",
    ),
    (
        "Win",
        "Bring every opponent to 0 HP, and find offerings and materials of the region, to trade with others or on the market. If you lose or give up, you wake up at the shrine. If you \
         close the game, the battle waits for you.",
    ),
    (
        "Earn faith",
        "Press V to support a side. It earns faith from the duels you win in the Forest of Magic and on Youkai Mountain, and may lead there for a week.",
    ),
    (
        "Spar",
        "Click another player outside the shrine and the village to ask for a duel. It is practice: nobody wins or loses anything.",
    ),
    (
        "Ranked duels",
        "Press R to look for an opponent from anywhere. Both have the same level, and only your rating changes.",
    ),
];

impl Shell {
    /// Whether the window has something to show while some features are off.
    pub fn offers(&self, window: Window, cx: &gpui::App) -> bool {
        match window {
            Window::Journal => {
                self.has(Feature::Story)
                    || self.has(Feature::Newspaper)
                    || self.offers(Window::Contests, cx)
                    || self.offers(Window::Ranking, cx)
            }
            Window::Friends => {
                self.has(Feature::Friends) || self.friends_view.read(cx).blocks_anybody()
            }
            Window::Guild => self.has(Feature::Guilds),
            Window::Market => {
                self.has(Feature::Market) || self.market_view.read(cx).holds_anything()
            }
            Window::Report => self.has(Feature::Reports),
            Window::Newspaper => self.has(Feature::Newspaper),
            Window::Contests => self.has(Feature::FactionContests),
            Window::Ranking => self.has(Feature::RankedDuels),
            _ => true,
        }
    }

    /// Let the player write a report about somebody.
    pub fn report(&mut self, number: u64, name: String, cx: &mut Context<Self>) {
        let heard = self.chat_view.read(cx).heard_from(number);
        self.report_view
            .update(cx, |report, cx| report.about(number, name, heard, cx));
        self.close_window(cx);
        self.toggle_window(Window::Report, cx);
    }

    /// Open a window, or close it if it is open.
    pub fn toggle_window(&mut self, window: Window, cx: &mut Context<Self>) {
        if self.window == Some(window) {
            self.close_window(cx);
            return;
        }
        self.close_window(cx);
        if window == Window::Cards {
            let (class, level) = (self.class, self.level);
            self.deck_view.update(cx, |deck, _| {
                deck.set_class(class, level);
                deck.set_scenario(None);
            });
        }
        if window == Window::Newspaper {
            self.newspaper_view.read(cx).read(0);
        }
        if window == Window::Contests {
            let _ = self
                .social_tx
                .send(crate::social_link::SocialCommand::ReadContests);
        }
        if window == Window::Ranking {
            let _ = self
                .social_tx
                .send(crate::social_link::SocialCommand::ReadRanking);
        }
        if window == Window::Bag {
            let _ = self
                .social_tx
                .send(crate::social_link::SocialCommand::ReadBag);
        }
        if window == Window::Market {
            self.market_view
                .update(cx, |market, _| market.set_open(true));
        }
        self.picked = None;
        self.window = Some(window);
        cx.notify();
    }

    pub fn close_window(&mut self, cx: &mut Context<Self>) {
        if self.window.take() == Some(Window::Cards) {
            self.remember_decks(cx);
        }
        self.guild_view.update(cx, |guild, _| guild.sure = None);
        self.market_view
            .update(cx, |market, _| market.set_open(false));
        if self.giving_up == GivingUp::Asked {
            self.giving_up = GivingUp::No;
        }
        cx.notify();
    }

    /// The character the player walks as, in the corner of the world.
    pub fn player_frame(&self, cx: &mut Context<Self>) -> AnyElement {
        theme::night()
            .id("player")
            .occlude()
            .w_full()
            .p_2()
            .flex()
            .items_center()
            .gap_3()
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(theme::GOLD)))
            .children(art::class_figure(self.class, 72.0).map(|f| img(f).w(px(51.0)).h(px(68.0))))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .child(theme::title(character_name(self.class)).text_lg())
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme::GOLD))
                                    .child(format!("Level {}", self.level)),
                            ),
                    )
                    .child(xp_bar(self.xp, self.level))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::MUTED))
                            .child(xp_text(self.xp, self.level)),
                    ),
            )
            .on_click(cx.listener(|shell, _, _, cx| shell.toggle_window(Window::Character, cx)))
            .into_any_element()
    }

    /// The bar with a button for every window.
    pub fn menu_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let bar = BAR.iter().filter(|entry| self.offers(entry.window, cx));
        let buttons = bar.map(|entry| {
            let open = self.window == Some(entry.window);
            div()
                .id(entry.title)
                // With the chat beside it, the bar just fits into 1280 pixels.
                .min_w(px(52.0))
                .px(px(3.0))
                .py_1()
                .flex()
                .flex_col()
                .items_center()
                .rounded_sm()
                .cursor_pointer()
                .bg(rgba(if open { 0x453653ff } else { 0 }))
                .hover(|s| s.bg(rgb(theme::PANEL)))
                .child(
                    div()
                        .relative()
                        .w(px(50.0))
                        .flex()
                        .justify_center()
                        .children(entry.icon.image(26.0).map(|i| img(i).size(px(26.0))))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .child(theme::keycap(entry.cap)),
                        ),
                )
                .child(div().text_xs().whitespace_nowrap().child(entry.title))
                .on_click(cx.listener(|shell, _, _, cx| shell.toggle_window(entry.window, cx)))
        });
        div()
            .absolute()
            .bottom_4()
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(theme::night().occlude().p_1().flex().children(buttons))
            .into_any_element()
    }

    /// The open window, if there is one.
    pub fn open_window(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let window = self.window?;
        let entry = BAR.iter().find(|e| e.window == window);
        let title = match window {
            Window::Report => "Report a player",
            Window::Newspaper => "Newspaper",
            Window::Contests => "Faith",
            Window::Ranking => "Ranked duels",
            _ => entry.map_or("", |entry| entry.title),
        };
        let content = self.window_content(window, cx);
        let close = theme::secondary("window-close", "×")
            .px_3()
            .py_0()
            .on_click(cx.listener(|shell, _, _, cx| shell.close_window(cx)));
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(theme::window(title, close).child(content))
                .into_any_element(),
        )
    }

    fn window_content(&self, window: Window, cx: &mut Context<Self>) -> AnyElement {
        match window {
            Window::Character => self.character(cx),
            Window::Cards => self.deck_view.clone().into_any_element(),
            Window::Map => self.zone_view.update(cx, |zone, cx| zone.large_map(cx)),
            Window::Journal => self.journal(cx),
            Window::Friends => self.friends_view.clone().into_any_element(),
            Window::Guild => self.guild_view.clone().into_any_element(),
            Window::Bag => self.bag_view.clone().into_any_element(),
            Window::Market => self.market_view.clone().into_any_element(),
            Window::Help => how_to_play(),
            Window::Menu => self.menu(cx),
            Window::Report => self.report_view.clone().into_any_element(),
            Window::Newspaper => self.newspaper_view.clone().into_any_element(),
            Window::Contests => self.contest_view.clone().into_any_element(),
            Window::Ranking => self.ranking_view.clone().into_any_element(),
        }
    }

    fn character(&self, cx: &mut Context<Self>) -> AnyElement {
        let (level, class) = (self.level, self.class);
        let budgets = kit_for_tier(class, kit_tier_for_level(level)).budgets;
        let bonus = milestone_budget_bonus(level);
        let stat = |value: u32, label: &'static str, color: u32| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    theme::title(value.to_string())
                        .text_2xl()
                        .text_color(rgb(color)),
                )
                .child(div().text_xs().text_color(rgb(theme::MUTED)).child(label))
        };
        let milestones = MILESTONES.iter().map(|(at, what)| {
            let reached = level >= *at;
            div()
                .flex()
                .gap_3()
                .text_sm()
                .text_color(rgb(if reached { theme::TEXT } else { theme::MUTED }))
                .child(
                    div()
                        .w(px(70.0))
                        .flex_none()
                        .text_color(rgb(if reached { theme::GOLD } else { theme::MUTED }))
                        .child(format!("Level {at}")),
                )
                .child(*what)
        });
        let roster =
            ROSTER.iter().map(|entry| {
                let current = entry.class == class;
                div()
                    .id(entry.name)
                    .flex_1()
                    .p_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(if current { theme::GOLD } else { theme::LINE }))
                    .hover(|s| s.border_color(rgb(theme::GOLD)))
                    .cursor_pointer()
                    .children(
                        art::class_figure(entry.class, 56.0)
                            .map(|f| img(f).w(px(36.0)).h(px(48.0))),
                    )
                    .child(
                        div()
                            .child(theme::title(character_name(entry.class)))
                            .child(div().text_xs().text_color(rgb(theme::MUTED)).child(
                                if current {
                                    "With you now"
                                } else {
                                    "Take along"
                                },
                            )),
                    )
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.set_character(entry.class, cx);
                        cx.notify();
                    }))
            });
        let heading = |text: &'static str| theme::title(text).text_color(rgb(theme::GOLD));
        let about = ROSTER.iter().find(|entry| entry.class == class);
        div()
            .w(px(680.0))
            .flex()
            .gap_6()
            .child(
                div()
                    .w(px(210.0))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .children(
                        art::class_figure(class, 230.0).map(|f| img(f).w(px(172.0)).h(px(230.0))),
                    )
                    .children(about.map(|entry| {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(theme::title(entry.name).text_xl())
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(theme::MUTED))
                                    .child(entry.title),
                            )
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .justify_between()
                                    .child(theme::title(format!("Level {level}")).text_xl())
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(rgb(theme::MUTED))
                                            .child(xp_text(self.xp, level)),
                                    ),
                            )
                            .child(xp_bar(self.xp, level)),
                    )
                    .child(
                        div()
                            .flex()
                            .child(stat(budgets.0 + bonus.0, "action points", theme::GOLD))
                            .child(stat(budgets.1 + bonus.1, "steps", theme::ALLY))
                            .child(stat(
                                kit_tier_for_level(level) as u32,
                                "cards",
                                theme::PAPER,
                            ))
                            .child(stat(
                                spell_point_allowance(level),
                                "spell points",
                                theme::PAPER,
                            )),
                    )
                    .child(heading("What levels bring"))
                    .children(milestones)
                    .child(heading("Who fights for you"))
                    .child(div().flex().gap_2().children(roster)),
            )
            .into_any_element()
    }

    /// The chapters so far, and what was done in them. Nothing that is still to
    /// come is given away.
    fn journal(&self, cx: &mut Context<Self>) -> AnyElement {
        let finished = self.story_view.read(cx).finished();
        let all = steps();
        let done = finished.flatten();
        let done = done.and_then(|id| all.iter().position(|s| s.id == id));
        let done = done.map_or(0, |i| i + 1);
        let known = match self.has(Feature::Story) {
            true => &all[..(done + 1).min(all.len())],
            false => &[],
        };
        let chapters = chapters().iter().enumerate().filter_map(|(n, chapter)| {
            let steps: Vec<_> = known
                .iter()
                .enumerate()
                .filter(|(_, step)| step.chapter == chapter.id)
                .map(|(i, step)| {
                    let over = i < done;
                    div()
                        .flex()
                        .gap_3()
                        .text_sm()
                        .text_color(rgb(if over { theme::MUTED } else { theme::TEXT }))
                        .child(
                            div()
                                .w(px(16.0))
                                .flex_none()
                                .text_color(rgb(theme::GOLD))
                                .child(if over { "✓" } else { "→" }),
                        )
                        .child(div().flex_1().min_w_0().child(step.goal))
                })
                .collect();
            (!steps.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        theme::title(format!("Chapter {}: {}", n + 1, chapter.title))
                            .text_lg()
                            .text_color(rgb(theme::GOLD)),
                    )
                    .children(steps)
            })
        });
        let links = [
            (Window::Newspaper, "newspaper", "Read the newspaper (N)"),
            (Window::Contests, "contests", "Support a side (V)"),
            (Window::Ranking, "ranking", "Ranked duels (R)"),
        ];
        let links = links.map(|(window, id, label)| {
            self.offers(window, cx).then(|| {
                theme::secondary(id, label)
                    .on_click(cx.listener(move |shell, _, _, cx| shell.toggle_window(window, cx)))
            })
        });
        let links = div().flex().gap_3().children(links.into_iter().flatten());
        let note = if !self.has(Feature::Story) {
            None
        } else if finished.is_none() {
            Some("The ledger has not arrived yet.")
        } else if done == all.len() {
            Some("The next chapter is still being written.")
        } else {
            None
        };
        div()
            .id("journal")
            .w(px(560.0))
            .max_h(px(480.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .child(links)
            .children(chapters)
            .children(note)
            .into_any_element()
    }

    /// Settings, and the ways out.
    fn menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let row = |label: &'static str| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(label)
        };
        let choice = |id: &'static str, label: &'static str, on: bool| {
            theme::secondary(id, label)
                .py_1()
                .border_color(rgb(if on { theme::GOLD } else { theme::LINE }))
                .text_color(rgb(if on { theme::GOLD } else { theme::TEXT }))
        };
        let size = self.config.text_size;
        let sizes = TextSize::ALL.map(|(value, label)| {
            choice(label, label, size == value).on_click(cx.listener(move |shell, _, _, cx| {
                shell.config.text_size = value;
                crate::config::save(&shell.config);
                cx.notify();
            }))
        });
        let full = self.config.full_screen;
        let screens = [("Window", false), ("Full screen", true)].map(|(label, value)| {
            choice(label, label, full == value).on_click(cx.listener(
                move |shell, _, window, cx| {
                    shell.set_full_screen(value, window);
                    cx.notify();
                },
            ))
        });
        let fighting = self.screen == Screen::Battle && self.battle_view.read(cx).running();
        let asked = self.giving_up == GivingUp::Asked;
        let give_up = fighting.then(|| {
            let label = match asked {
                true => "Really give up? You lose the duel.",
                false => "Give up the duel",
            };
            theme::secondary("give-up", label)
                .border_color(rgb(if asked { theme::FOE } else { theme::LINE }))
                .on_click(cx.listener(|shell, _, _, cx| shell.give_up(cx)))
        });
        let sign_out = self.signed_in.then(|| {
            theme::secondary("sign-out", "Sign out and quit").on_click(cx.listener(
                |shell, _, _, cx| match shell.session_store.delete() {
                    Ok(()) => cx.quit(),
                    Err(e) => eprintln!("could not sign out: {e}"),
                },
            ))
        });
        div()
            .w(px(420.0))
            .flex()
            .flex_col()
            .gap_4()
            .child(row("Text size").child(div().flex().gap_2().children(sizes)))
            .child(row("Display").child(div().flex().gap_2().children(screens)))
            .child(div().h(px(1.0)).bg(rgb(theme::LINE)))
            .children(give_up)
            .children(sign_out)
            .child(
                theme::secondary("quit", "Quit the game")
                    .on_click(cx.listener(|_, _, _, cx| cx.quit())),
            )
            .child(div().text_xs().text_color(rgb(theme::MUTED)).child(
                "A duel waits for you when you quit. Your place in the world is always saved.",
            ))
            .into_any_element()
    }
}

fn how_to_play() -> AnyElement {
    let steps = STEPS_TO_PLAY.iter().map(|(name, text)| {
        div()
            .flex()
            .gap_4()
            .child(
                theme::title(*name)
                    .w(px(90.0))
                    .flex_none()
                    .text_color(rgb(theme::GOLD)),
            )
            .child(div().flex_1().min_w_0().text_sm().child(*text))
    });
    div()
        .w(px(580.0))
        .flex()
        .flex_col()
        .gap_3()
        .children(steps)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_has_one_button_and_a_key_of_its_own() {
        for (i, a) in BAR.iter().enumerate() {
            for b in &BAR[i + 1..] {
                assert!(a.window != b.window && a.key != b.key, "{}", a.title);
            }
        }
    }

    #[test]
    fn the_xp_bar_starts_again_with_each_level() {
        assert_eq!(xp_in_level(0, 1), (0, 100));
        assert_eq!(xp_in_level(100, 2), (0, 200));
        assert_eq!(xp_in_level(250, 2), (150, 200));
    }

    #[test]
    fn the_milestones_match_the_rules() {
        assert_eq!((spell_point_allowance(1), spell_point_allowance(2)), (0, 1));
        let ap = |level| kit_for_tier(0, kit_tier_for_level(level)).budgets.0;
        assert_eq!(ap(5), ap(4) + 1);
        assert_eq!([2, 3, 4, 5].map(kit_tier_for_level), [1, 2, 2, 3]);
        assert_eq!(
            [6, 7, 9].map(milestone_budget_bonus),
            [(0, 0), (1, 0), (2, 1)]
        );
    }
}
