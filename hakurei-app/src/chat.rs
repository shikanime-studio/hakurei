//! The chat panel: what players say, and the line to answer in.

use std::collections::VecDeque;
use std::ops::Range;

use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, HighlightStyle,
    InteractiveElement, InteractiveText, IntoElement, ParentElement, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, StyledText, Subscription, Window, div, px,
    rgb, rgba,
};
use hakurei_client::world::say_request::To;
use hakurei_client::world::social_event::Event;
use hakurei_client::world::{ChatMessage, Nearby, Player, ToGroup, ToGuild};
use hakurei_content::FEAST_OFFERINGS;
use tokio::sync::mpsc;

use crate::player_menu::Picked;
use crate::social_link::{SocialCommand, SocialUpdate};
use crate::text_input::{InputEvent, TextInput};
use crate::theme;

/// Lines the panel remembers.
const REMEMBERED: usize = 200;
/// The longest message the server takes, and room for a command before it.
const LONGEST_TEXT: usize = 200;
const LONGEST_COMMAND: usize = LONGEST_TEXT + 24;

const HELP: &str = "Type to talk to everyone near. /w Name text whispers to one player. \
                    /g Text talks to your group. /invite Name asks a player to join it. \
                    /leave leaves it. /gu Text talks to your guild. /friend Name asks to be friends. /name NewName changes your name.";

/// Most messages of a player that go along with a report.
const HEARD: usize = 10;

/// One entry of the log. A click on the name opens the player's menu.
struct Entry {
    text: SharedString,
    /// Changes with the theme.
    color: fn() -> u32,
    /// Where in the text the other player's name is, and who they are.
    name: Option<(Range<usize>, Player)>,
    /// What the other player said, if it was them.
    said: Option<String>,
}

impl Entry {
    fn note(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            color: theme::soft,
            name: None,
            said: None,
        }
    }

    fn message(message: ChatMessage, me: Option<u64>) -> Self {
        let from = message.from.unwrap_or_default();
        let mine = me == Some(from.number);
        let other = !mine || message.whisper_to.is_some();
        let (lead, who, color): (_, _, fn() -> u32) = match message.whisper_to {
            Some(to) if mine => ("To ", to, theme::whisper),
            Some(_) => ("From ", from, theme::whisper),
            None if message.to_group => ("Group, ", from, theme::errand),
            None if message.to_guild => ("Guild, ", from, theme::guild),
            None => ("", from, theme::ink),
        };
        let name = &who.name;
        let at = lead.len()..lead.len() + name.len();
        Self {
            text: format!("{lead}{name}: {}", message.text).into(),
            color,
            name: other.then_some((at, who)),
            said: (!mine).then_some(message.text),
        }
    }
}

/// What the player means by a line.
#[derive(Debug, PartialEq)]
enum Line {
    Nearby(String),
    Whisper(String, String),
    Name(String),
    Group(String),
    Guild(String),
    Invite(String),
    Leave,
    Friend(String),
    Help,
}

/// The first `words` words of a text, and the rest.
fn split_words(text: &str, words: usize) -> Option<(&str, &str)> {
    let (at, _) = text.match_indices(' ').nth(words - 1)?;
    Some((&text[..at], text[at..].trim_start()))
}

impl Line {
    fn read(line: &str) -> Option<Self> {
        let line = line.trim();
        let Some(command) = line.strip_prefix('/') else {
            return (!line.is_empty()).then(|| Self::Nearby(line.into()));
        };
        let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
        let rest = rest.trim_start();
        Some(match verb.to_ascii_lowercase().as_str() {
            "w" | "whisper" => {
                // The names the server gives have two words.
                let start = rest.get(..10).unwrap_or_default();
                let words = 1 + usize::from(start.eq_ignore_ascii_case("traveller "));
                match split_words(rest, words) {
                    Some((name, text)) if !text.is_empty() => {
                        Self::Whisper(name.into(), text.into())
                    }
                    _ => Self::Help,
                }
            }
            "g" | "group" if !rest.is_empty() => Self::Group(rest.into()),
            "gu" | "guild" if !rest.is_empty() => Self::Guild(rest.into()),
            "invite" if !rest.is_empty() => Self::Invite(rest.into()),
            "friend" if !rest.is_empty() => Self::Friend(rest.into()),
            "leave" => Self::Leave,
            "name" if !rest.is_empty() => Self::Name(rest.into()),
            _ => Self::Help,
        })
    }
}

pub struct Chat {
    log: VecDeque<Entry>,
    input: Entity<TextInput>,
    scroll: ScrollHandle,
    /// The player's own number, once the server has told it.
    me: Option<u64>,
    /// Whether a battle needs most of the screen.
    small: bool,
    commands: mpsc::UnboundedSender<SocialCommand>,
    picked: mpsc::UnboundedSender<Picked>,
    _input_events: Subscription,
}

impl Focusable for Chat {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Chat {
    pub fn new(
        commands: mpsc::UnboundedSender<SocialCommand>,
        picked: mpsc::UnboundedSender<Picked>,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new("Press Enter to talk", LONGEST_COMMAND, cx));
        let events = cx.subscribe(&input, |chat, _, InputEvent::Submitted, cx| {
            chat.submit(cx);
        });
        Self {
            log: VecDeque::new(),
            input,
            scroll: ScrollHandle::new(),
            me: None,
            small: false,
            commands,
            picked,
            _input_events: events,
        }
    }

    /// The last messages from a player, the oldest first.
    pub fn heard_from(&self, number: u64) -> Vec<String> {
        let theirs = |entry: &Entry| {
            let (_, who) = entry.name.as_ref()?;
            entry.said.clone().filter(|_| who.number == number)
        };
        let mut heard: Vec<_> = self.log.iter().rev().filter_map(theirs).collect();
        heard.truncate(HEARD);
        heard.reverse();
        heard
    }

    pub fn set_small(&mut self, small: bool) {
        if self.small != small {
            self.small = small;
            self.scroll.scroll_to_bottom();
        }
    }

    /// Whether the player is writing. Shortcuts of a single key must not fire
    /// then.
    pub fn is_typing(&self, window: &Window, cx: &gpui::App) -> bool {
        self.input.read(cx).is_focused(window)
    }

    pub fn apply(&mut self, update: SocialUpdate, cx: &mut Context<Self>) {
        match update {
            SocialUpdate::Me(Player { number, name }) => {
                if self.me.replace(number).is_none() {
                    self.add(Entry::note(format!("You are called {name}. {HELP}")));
                } else {
                    self.add(Entry::note("You can hear the others again."));
                }
            }
            SocialUpdate::Renamed(me) => {
                self.add(Entry::note(format!("You are called {} now.", me.name)));
            }
            SocialUpdate::Event(event) => match event.event {
                Some(Event::Message(message)) => self.add(Entry::message(message, self.me)),
                Some(Event::InvitationDeclined(declined)) => {
                    let by = declined.by.unwrap_or_default().name;
                    self.add(Entry::note(format!("{by} would rather not join you.")));
                }
                Some(Event::TradeDeclined(declined)) => {
                    let by = declined.by.unwrap_or_default().name;
                    self.add(Entry::note(format!("{by} does not want to trade.")));
                }
                Some(Event::LotSold(sold)) => {
                    let items = sold.lot.and_then(|lot| lot.items).unwrap_or_default();
                    if let Some(item) = hakurei_content::find_item(&items.item) {
                        self.add(Entry::note(format!(
                            "Somebody bought your {} × {}.",
                            items.count, item.name
                        )));
                    }
                }
                // The link asks for what has changed instead, and `None` is from a
                // newer server.
                Some(
                    Event::GroupChanged(_)
                    | Event::FriendsChanged(_)
                    | Event::GuildChanged(_)
                    | Event::BagChanged(_)
                    | Event::TradeChanged(_)
                    // The panel at the group says it.
                    | Event::SparAsked(_),
                )
                | None => {}
            },
            SocialUpdate::Invited(name) => {
                self.add(Entry::note(format!("You asked {name} to join you.")));
            }
            SocialUpdate::InvitedToGuild(name) => {
                self.add(Entry::note(format!("You invited {name} to your guild.")));
            }
            SocialUpdate::AskedTrade(name) => {
                self.add(Entry::note(format!("You asked {name} to trade.")));
            }
            SocialUpdate::Reported(name) => {
                self.add(Entry::note(format!(
                    "Thank you. Your report about {name} has arrived."
                )));
            }
            // For their panels.
            SocialUpdate::Group(_)
            | SocialUpdate::Guild(_)
            | SocialUpdate::Friends(_)
            | SocialUpdate::AskedFriend(..) => {}
            SocialUpdate::Market(_)
            | SocialUpdate::Listed
            | SocialUpdate::Newspaper(_)
            | SocialUpdate::Contests(_) => {}
            SocialUpdate::Incident(_) | SocialUpdate::Errands(_) | SocialUpdate::Ranking(_) => {}
            SocialUpdate::Feasted(_) => self.add(Entry::note(format!(
                "You eat, you drink, and in the end everybody shares what is left: \
                 {FEAST_OFFERINGS} offerings for you."
            ))),
            SocialUpdate::Donated(this_week) => self.add(Entry::note(format!(
                "The coins fall into the box, and Reimu looks up from her tea. You have given \
                 {this_week} this week."
            ))),
            SocialUpdate::Bag(_) | SocialUpdate::Trade(_) | SocialUpdate::Offered(_) => {}
            SocialUpdate::Refused(why) | SocialUpdate::OfferRefused(why) => {
                self.add(Entry::note(why))
            }
            SocialUpdate::Silent => self.add(Entry::note("You cannot hear the others any more.")),
        }
        cx.notify();
    }

    /// Tell the player something.
    pub fn note(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.add(Entry::note(text));
        cx.notify();
    }

    fn add(&mut self, entry: Entry) {
        // Somebody who reads older lines stays where they are.
        let below = self.scroll.max_offset().y + self.scroll.offset().y;
        if below < px(8.0) {
            self.scroll.scroll_to_bottom();
        }
        self.log.push_back(entry);
        if self.log.len() > REMEMBERED {
            self.log.pop_front();
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let line = Line::read(self.input.read(cx).text());
        self.input.update(cx, |input, cx| input.set_text("", cx));
        self.scroll.scroll_to_bottom();
        let command = match line {
            None => return,
            Some(Line::Help) => {
                self.add(Entry::note(HELP));
                cx.notify();
                return;
            }
            Some(Line::Nearby(text)) => SocialCommand::Say {
                text,
                to: To::Nearby(Nearby {}),
            },
            Some(Line::Whisper(name, text)) => SocialCommand::Say {
                text,
                to: To::Whisper(name),
            },
            Some(Line::Group(text)) => SocialCommand::Say {
                text,
                to: To::Group(ToGroup {}),
            },
            Some(Line::Guild(text)) => SocialCommand::Say {
                text,
                to: To::Guild(ToGuild {}),
            },
            Some(Line::Invite(name)) => SocialCommand::Invite(name),
            Some(Line::Friend(name)) => SocialCommand::AskFriend(name),
            Some(Line::Leave) => SocialCommand::LeaveGroup,
            Some(Line::Name(name)) => SocialCommand::Rename(name),
        };
        let _ = self.commands.send(command);
        cx.notify();
    }

    /// Start a whisper to a player.
    pub fn whisper_to(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_text(&format!("/w {name} "), cx);
        });
        let input = self.input.focus_handle(cx);
        window.focus(&input, cx);
        cx.notify();
    }

    fn entry(&self, index: usize, entry: &Entry) -> impl IntoElement {
        let text = StyledText::new(entry.text.clone());
        let row = div()
            .id(("line", index))
            .role(gpui::Role::Label)
            .aria_value(entry.text.clone())
            .text_color(rgb((entry.color)()));
        let Some((at, who)) = entry.name.clone() else {
            return row.child(text);
        };
        let bold = HighlightStyle {
            color: Some(rgb(theme::ally()).into()),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let picked = self.picked.clone();
        row.child(
            InteractiveText::new(
                ("chat-entry", index),
                text.with_highlights([(at.clone(), bold)]),
            )
            .on_click(vec![at], move |_, window, _| {
                let _ = picked.send(Picked {
                    number: who.number,
                    name: who.name.clone().into(),
                    cell: None,
                    here: true,
                    at: window.mouse_position(),
                });
            }),
        )
    }
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typing = self.is_typing(window, cx);
        let (wide, high) = if self.small {
            (280.0, 150.0)
        } else {
            (306.0, 220.0)
        };
        // Large text leaves room for the newest line only, until the player types.
        let high = match theme::is_large() && !typing {
            true => 84.0,
            false => high,
        };
        let entries: Vec<_> = self
            .log
            .iter()
            .enumerate()
            .map(|(index, entry)| self.entry(index, entry).into_any_element())
            .collect();
        div()
            .id("chat")
            .occlude()
            .w(theme::u(wide))
            .max_h(theme::u(high))
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .border_2()
            .border_color(rgb(if typing {
                theme::accent()
            } else {
                theme::line()
            }))
            .bg(rgba(theme::sheet() << 8 | 0xf2))
            .text_color(rgb(theme::ink()))
            .text_sm()
            .line_height(theme::u(19.0))
            .child(
                div()
                    .id("chat-log")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .children(entries),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .border_1()
                    .border_color(rgb(theme::edge()))
                    .bg(rgb(theme::page()))
                    .child(self.input.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read_as_the_player_means_them() {
        let whisper = |name: &str, text: &str| Some(Line::Whisper(name.into(), text.into()));
        for (line, meant) in [
            ("  ", None),
            (" hello there ", Some(Line::Nearby("hello there".into()))),
            (
                "/w Kosuzu are you there",
                whisper("Kosuzu", "are you there"),
            ),
            ("/W Traveller 12 hi", whisper("Traveller 12", "hi")),
            ("/w Kosuzu", Some(Line::Help)),
            ("/w Traveller 12", Some(Line::Help)),
            ("/w 霊夢霊夢 hi", whisper("霊夢霊夢", "hi")),
            ("/name Kosuzu", Some(Line::Name("Kosuzu".into()))),
            ("/g over here", Some(Line::Group("over here".into()))),
            ("/g", Some(Line::Help)),
            (
                "/invite Traveller 12",
                Some(Line::Invite("Traveller 12".into())),
            ),
            ("/friend Ann", Some(Line::Friend("Ann".into()))),
            ("/gu hi all", Some(Line::Guild("hi all".into()))),
            ("/leave", Some(Line::Leave)),
            ("/name", Some(Line::Help)),
            ("/dance", Some(Line::Help)),
        ] {
            assert_eq!(Line::read(line), meant, "{line:?}");
        }
    }

    #[test]
    fn a_whisper_names_the_other_player() {
        let player = |number, name: &str| {
            Some(Player {
                number,
                name: name.into(),
            })
        };
        let whisper = ChatMessage {
            from: player(1, "Ann"),
            text: "hi".into(),
            whisper_to: player(2, "Bob"),
            ..Default::default()
        };
        let sent = Entry::message(whisper.clone(), Some(1));
        assert_eq!(sent.text.as_str(), "To Bob: hi");
        assert_eq!(&sent.text[sent.name.unwrap().0], "Bob");
        let got = Entry::message(whisper.clone(), Some(2));
        assert_eq!(got.text.as_str(), "From Ann: hi");
        let aloud = ChatMessage {
            whisper_to: None,
            ..whisper
        };
        assert!(
            Entry::message(aloud.clone(), Some(1)).name.is_none(),
            "one's own"
        );
        let group = ChatMessage {
            to_group: true,
            ..aloud
        };
        let got = Entry::message(group.clone(), Some(2));
        assert_eq!(got.text.as_str(), "Group, Ann: hi");
        assert_eq!(&got.text[got.name.unwrap().0], "Ann");
        assert!(Entry::message(group, Some(1)).name.is_none(), "one's own");
    }
}
