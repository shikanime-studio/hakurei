//! The window with the player's friends: who is in the game and where, and who
//! asks to be one. Also whom the player blocks.

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Window, div, rgb,
};
use hakurei_client::world::{Friend, Friends, Player};
use tokio::sync::mpsc;

use crate::player_menu::Picked;
use crate::social_link::{SocialCommand, SocialUpdate};
use crate::text_input::{InputEvent, TextInput};
use crate::theme;

/// The longest name is "Traveller" with a number.
pub const LONGEST_NAME: usize = 30;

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

fn whereabouts(zone_id: &str, in_battle: bool) -> &'static str {
    match zone_id {
        "" => "away",
        _ if in_battle => "in a duel",
        id => hakurei_content::find_zone(id).map_or("somewhere", |zone| zone.name),
    }
}

/// A player in a list, as those who know them well see them.
pub struct Seen<'a> {
    pub player: Player,
    /// What else there is to say, or nothing.
    pub note: &'static str,
    pub level: u32,
    /// Empty while they are away.
    pub zone_id: &'a str,
    pub in_battle: bool,
}

/// The line of a list that shows a player. A click opens their menu, if it is
/// given where to ask for that.
pub fn player_row(
    list: &'static str,
    seen: Seen,
    menu: Option<mpsc::UnboundedSender<Picked>>,
) -> impl IntoElement + use<> {
    let here = !seen.zone_id.is_empty();
    let Player { number, name } = seen.player;
    let label = format!("{name}, level {}", seen.level);
    let muted = |text: &'static str| div().text_sm().text_color(rgb(theme::soft())).child(text);
    let row = div()
        .id((list, number as usize))
        .px_2()
        .py_1()
        .flex()
        .items_baseline()
        .gap_3()
        .rounded_xs()
        .text_color(rgb(if here { theme::ink() } else { theme::soft() }))
        .child(theme::title(name.clone()))
        .child(div().flex_1().child(muted(seen.note)))
        .child(muted(whereabouts(seen.zone_id, seen.in_battle)))
        .child(
            div()
                .w(theme::u(60.0))
                .text_sm()
                .text_right()
                .text_color(rgb(theme::accent()))
                .child(format!("Level {}", seen.level)),
        );
    let Some(menu) = menu else {
        return row;
    };
    theme::pressable(row, gpui::Role::Button, label)
        .hover(|s| s.bg(rgb(theme::mist())))
        .on_click(move |event: &gpui::ClickEvent, _, _| {
            let _ = menu.send(Picked {
                number,
                name: name.clone().into(),
                cell: None,
                here,
                at: event.position(),
            });
        })
}

/// The frame of a line that the player writes in.
pub fn field(input: &Entity<TextInput>) -> gpui::Div {
    div()
        .px_2()
        .py_1()
        .border_1()
        .border_color(rgb(theme::edge()))
        .bg(rgb(theme::page()))
        .child(input.clone())
}

/// Where the player writes a name, and the button that sends it.
pub fn name_field(
    input: &Entity<TextInput>,
    button: gpui::Stateful<gpui::Div>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(field(input).flex_1())
        .child(button.px_4().py_1())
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
    let missing = |these: &[Player], those: &[Player], text: &str| -> Vec<String> {
        let gone = these
            .iter()
            .filter(|p| those.iter().all(|q| q.number != p.number));
        gone.map(|p| text.replace("{}", &p.name)).collect()
    };
    news.extend(missing(
        &after.blocked,
        &old.blocked,
        "You have blocked {} and will not hear from them. They are not told.",
    ));
    news.extend(missing(
        &old.blocked,
        &after.blocked,
        "You no longer block {}.",
    ));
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

    pub fn blocks(&self, number: u64) -> bool {
        let mut blocked = self.friends.iter().flat_map(|friends| &friends.blocked);
        blocked.any(|p| p.number == number)
    }

    pub fn blocks_anybody(&self) -> bool {
        self.friends.as_ref().is_some_and(|f| !f.blocked.is_empty())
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

    fn friend(&self, friend: &Friend) -> impl IntoElement + use<> {
        let seen = Seen {
            player: player(friend).clone(),
            note: "",
            level: friend.level,
            zone_id: &friend.zone_id,
            in_battle: friend.in_battle,
        };
        player_row("friend", seen, Some(self.picked.clone()))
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

    fn blocked(&self, player: &Player, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let number = player.number;
        div()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .text_color(rgb(theme::soft()))
            .child(div().flex_1().child(format!("{} is blocked", player.name)))
            .child(
                theme::secondary(("unblock", number as usize), "Unblock")
                    .px_3()
                    .py_1()
                    .on_click(cx.listener(move |window, _, _, _| {
                        let _ = window.commands.send(SocialCommand::Unblock(number));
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
            rows.push(self.friend(friend).into_any_element());
        }
        for player in &all.asked {
            rows.push(self.waiting(player, false, cx).into_any_element());
        }
        for player in &all.blocked {
            rows.push(self.blocked(player, cx).into_any_element());
        }
        let empty = rows.is_empty().then(|| {
            let text = match self.friends {
                Some(_) => "Nobody yet. Ask somebody by name, or click them in the world.",
                None => "The server has not answered yet.",
            };
            div().px_2().text_color(rgb(theme::soft())).child(text)
        });
        div()
            .w(theme::wide(460.0))
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .id("friends")
                    .max_h(theme::u(360.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    // The last button's border.
                    .pb(theme::u(2.0))
                    .children(rows)
                    .children(empty),
            )
            .child(name_field(
                &self.input,
                theme::primary("ask-friend", "Ask")
                    .on_click(cx.listener(|window, _, _, cx| window.ask(cx))),
            ))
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
        assert_eq!(whereabouts("misty_lake", false), "Misty Lake");
        let blocks = Friends {
            blocked: vec![named(3, "Bo")],
            ..Default::default()
        };
        assert!(super::news(None, &blocks).is_empty());
        let block = "You have blocked Bo and will not hear from them. They are not told.";
        assert_eq!(super::news(Some(&none), &blocks), [block]);
        let free = super::news(Some(&blocks), &none);
        assert_eq!(free, ["You no longer block Bo."]);
    }
}
