//! The window with the player's friends: who is in the game and where, and who
//! asks to be one.

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px, rgb,
};
use hakurei_client::world::{Friend, Friends, Player};
use tokio::sync::mpsc;

use crate::player_menu::Picked;
use crate::social_link::{SocialCommand, SocialUpdate};
use crate::text_input::{InputEvent, TextInput};
use crate::theme;

/// The longest name is "Traveller" with a number.
const LONGEST_NAME: usize = 30;

pub struct FriendsWindow {
    /// Not known until the server has told them.
    friends: Option<Friends>,
    input: Entity<TextInput>,
    commands: mpsc::UnboundedSender<SocialCommand>,
    picked: mpsc::UnboundedSender<Picked>,
    _input_events: Subscription,
}

fn player(friend: &Friend) -> &Player {
    static NOBODY: Player = Player {
        number: 0,
        name: String::new(),
    };
    friend.player.as_ref().unwrap_or(&NOBODY)
}

fn is_here(friend: &Friend) -> bool {
    !friend.zone_id.is_empty()
}

fn whereabouts(friend: &Friend) -> &'static str {
    if !is_here(friend) {
        "away"
    } else if friend.in_battle {
        "in a duel"
    } else {
        hakurei_content::find_zone(&friend.zone_id).map_or("somewhere", |zone| zone.name)
    }
}

/// What the chat tells the player when their friends change.
fn news(before: Option<&Friends>, after: &Friends) -> Vec<String> {
    let none = Friends::default();
    let old = before.unwrap_or(&none);
    let mut news = Vec::new();
    let asked = |host: &&Player| old.requests.iter().all(|p| p.number != host.number);
    news.extend(after.requests.iter().filter(asked).map(|p| {
        let name = &p.name;
        format!("{name} asks to be your friend. Press O to answer.")
    }));
    // The first look finds friends who are not new.
    if before.is_none() {
        return news;
    }
    for friend in &after.friends {
        let (number, name) = (player(friend).number, &player(friend).name);
        match old.friends.iter().find(|f| player(f).number == number) {
            None => news.push(format!("{name} is your friend now.")),
            Some(before) if !is_here(before) && is_here(friend) => {
                news.push(format!("Your friend {name} is in Gensokyo now."));
            }
            _ => {}
        }
    }
    news
}

impl FriendsWindow {
    pub fn new(
        commands: mpsc::UnboundedSender<SocialCommand>,
        picked: mpsc::UnboundedSender<Picked>,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new("Name of a player", LONGEST_NAME, cx));
        let events = cx.subscribe(&input, |window: &mut Self, _, InputEvent::Submitted, cx| {
            window.ask(cx);
        });
        Self {
            friends: None,
            input,
            commands,
            picked,
            _input_events: events,
        }
    }

    /// Whether a player is a friend, or one of the two has asked the other.
    pub fn knows(&self, number: u64) -> bool {
        self.friends.as_ref().is_some_and(|friends| {
            let mut waiting = friends.asked.iter().chain(&friends.requests);
            let friends = &friends.friends;
            friends.iter().any(|f| player(f).number == number)
                || waiting.any(|p| p.number == number)
        })
    }

    /// Take in what the server tells. Returns what the player should hear about.
    pub fn apply(&mut self, update: &SocialUpdate) -> Vec<String> {
        let (friends, asked) = match update {
            SocialUpdate::Friends(friends) => (friends, None),
            SocialUpdate::AskedFriend(name, friends) => (friends, Some(name)),
            _ => return Vec::new(),
        };
        let mut news = news(self.friends.as_ref(), friends);
        let waits = |name: &&String| {
            let mut asked = friends.asked.iter();
            asked.any(|p| p.name.eq_ignore_ascii_case(name))
        };
        if let Some(name) = asked.filter(waits) {
            news.push(format!("You asked {name} to be your friend."));
        }
        self.friends = Some(friends.clone());
        news
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let name = self.input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.input.update(cx, |input, cx| input.set_text("", cx));
        let _ = self.commands.send(SocialCommand::AskFriend(name));
    }

    fn friend(&self, friend: &Friend, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let here = is_here(friend);
        let Player { number, name } = player(friend).clone();
        let shown = name.clone();
        div()
            .id(("friend", number as usize))
            .px_2()
            .py_1()
            .flex()
            .items_baseline()
            .gap_3()
            .rounded_xs()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme::PANEL)))
            .text_color(rgb(if here { theme::TEXT } else { theme::MUTED }))
            .child(theme::title(shown).flex_1())
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::MUTED))
                    .child(whereabouts(friend)),
            )
            .child(
                div()
                    .w(px(60.0))
                    .text_sm()
                    .text_right()
                    .text_color(rgb(theme::GOLD))
                    .child(format!("Level {}", friend.level)),
            )
            .on_click(cx.listener(move |window, event: &gpui::ClickEvent, _, _| {
                let _ = window.picked.send(Picked {
                    number,
                    name: name.clone().into(),
                    cell: None,
                    here,
                    at: event.position(),
                });
            }))
    }

    /// Somebody who waits for an answer, or whose answer the player waits for.
    fn waiting(
        &self,
        player: &Player,
        asks: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let number = player.number;
        let id = number as usize;
        let text = match asks {
            true => format!("{} asks to be your friend", player.name),
            false => format!("{} has not answered yet", player.name),
        };
        let accept = asks.then(|| {
            theme::primary(("accept", id), "Accept")
                .px_3()
                .py_1()
                .on_click(cx.listener(move |window, _, _, _| {
                    let _ = window.commands.send(SocialCommand::AcceptFriend(number));
                }))
        });
        let label = if asks { "Decline" } else { "Take back" };
        div()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .child(div().flex_1().child(text))
            .children(accept)
            .child(
                theme::secondary(("refuse", id), label)
                    .px_3()
                    .py_1()
                    .on_click(cx.listener(move |window, _, _, _| {
                        let _ = window.commands.send(SocialCommand::RemoveFriend(number));
                    })),
            )
    }
}

impl Render for FriendsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut all = self.friends.clone().unwrap_or_default();
        // Those who are in the game first.
        all.friends
            .sort_by_key(|f| (!is_here(f), player(f).name.to_lowercase()));
        let mut rows: Vec<_> = Vec::new();
        for player in &all.requests {
            rows.push(self.waiting(player, true, cx).into_any_element());
        }
        for friend in &all.friends {
            rows.push(self.friend(friend, cx).into_any_element());
        }
        for player in &all.asked {
            rows.push(self.waiting(player, false, cx).into_any_element());
        }
        let empty = rows.is_empty().then(|| {
            let text = match self.friends {
                Some(_) => "Nobody yet. Ask somebody by name, or click them in the world.",
                None => "The server has not answered yet.",
            };
            div().px_2().text_color(rgb(theme::MUTED)).child(text)
        });
        div()
            .w(px(460.0))
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .id("friends")
                    .max_h(px(360.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    // The last button's border.
                    .pb(px(2.0))
                    .children(rows)
                    .children(empty),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .px_2()
                            .py_1()
                            .rounded_xs()
                            .border_1()
                            .border_color(rgb(theme::LINE))
                            .bg(rgb(theme::PANEL))
                            .child(self.input.clone()),
                    )
                    .child(
                        theme::primary("ask-friend", "Ask")
                            .px_4()
                            .py_1()
                            .on_click(cx.listener(|window, _, _, cx| window.ask(cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(number: u64, name: &str) -> Player {
        Player {
            number,
            name: name.into(),
        }
    }

    fn with(zone: &str) -> Friends {
        Friends {
            friends: vec![Friend {
                player: Some(named(2, "Ann")),
                level: 3,
                zone_id: zone.into(),
                in_battle: false,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn the_player_hears_about_their_friends() {
        let none = Friends::default();
        let asks = Friends {
            requests: vec![named(2, "Ann")],
            ..Default::default()
        };
        let request = ["Ann asks to be your friend. Press O to answer."];
        assert_eq!(news(None, &asks), request, "also after signing in");
        assert!(news(Some(&asks), &asks).is_empty());
        let (away, here) = (with(""), with("misty_lake"));
        assert_eq!(news(Some(&none), &away), ["Ann is your friend now."]);
        assert!(news(None, &here).is_empty());
        let came = ["Your friend Ann is in Gensokyo now."];
        assert_eq!(news(Some(&away), &here), came);
        assert!(news(Some(&here), &away).is_empty());
        assert_eq!(whereabouts(&here.friends[0]), "Misty Lake");
    }
}
