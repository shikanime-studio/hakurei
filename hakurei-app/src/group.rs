//! The player's group: who is in it and where they are, and who asks the player
//! to join theirs.

use std::time::{Duration, Instant};

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window, div, px, rgb,
};
use hakurei_client::world::social_event::Event;
use hakurei_client::world::{BattleCall, Group, GroupMember, Location, Player, SocialEvent};
use hakurei_core::world::grid::Coord;
use tokio::sync::mpsc;

use crate::player_menu::Picked;
use crate::social_link::{SocialCommand, SocialUpdate};
use crate::theme;

/// Most members of a group, as the server has it.
const GROUP_LIMIT: usize = 2;

/// The battle of a friend that the player wants to join.
#[derive(Debug, Clone)]
pub struct Joining {
    pub name: String,
    /// Where the friend stands.
    pub cell: Option<Coord>,
    pub battle: BattleCall,
    /// They want to fight the player, not to be helped.
    pub spar: bool,
}

/// How long somebody waits for an answer whether to spar.
const SPAR_WAITS: Duration = Duration::from_secs(60);

pub struct GroupPanel {
    /// Not known until the server has told it.
    group: Option<Group>,
    /// The player's own number.
    me: Option<u64>,
    commands: mpsc::UnboundedSender<SocialCommand>,
    picked: mpsc::UnboundedSender<Picked>,
    joining: mpsc::UnboundedSender<Joining>,
    /// Who asks to spar, in which battle, and since when.
    rival: Option<(Player, u64, Instant)>,
}

fn number(member: &GroupMember) -> u64 {
    member.player.as_ref().map_or(0, |player| player.number)
}

fn name(member: &GroupMember) -> &str {
    member.player.as_ref().map_or("", |player| &player.name)
}

/// Where somebody is, in a few words.
fn whereabouts(location: Option<&Location>) -> &'static str {
    match location {
        None => "away",
        Some(at) if at.battle_id.is_some() => "in a duel",
        Some(at) => hakurei_content::find_zone(&at.zone_id).map_or("somewhere", |zone| zone.name),
    }
}

/// What changed between two looks at the group, for the chat.
fn news(before: Option<&Group>, after: &Group, me: Option<u64>) -> Vec<String> {
    let none = Group::default();
    let old = before.unwrap_or(&none);
    let mut news = Vec::new();
    let absent = |from: &Group, member: &GroupMember| {
        from.members.iter().all(|m| number(m) != number(member)) && me != Some(number(member))
    };
    // The first look finds a group that is not new.
    if before.is_some() {
        let joined = after.members.iter().filter(|m| absent(old, m));
        news.extend(joined.map(|m| {
            let name = name(m);
            format!("{name} is in your group now. Write /g before a text for your group.")
        }));
        if after.members.is_empty() && !old.members.is_empty() {
            news.push("You are not in a group any more.".into());
        } else {
            let left = old.members.iter().filter(|m| absent(after, m));
            news.extend(left.map(|m| format!("{} has left your group.", name(m))));
        }
    }
    let asks =
        |from: &Group, host: &Player| from.invitations.iter().any(|h| h.number == host.number);
    let invited = after.invitations.iter().filter(|host| !asks(old, host));
    news.extend(invited.map(|host| format!("{} asks you to join their group.", host.name)));
    let called = |from: &Group, battle| {
        let mut calls = from.members.iter().filter_map(|m| m.call.as_ref());
        calls.any(|call| call.battle_id == battle)
    };
    for member in &after.members {
        if let Some(call) = &member.call
            && absent(&none, member)
            && !called(old, call.battle_id)
        {
            news.push(format!("{} waits for you in a duel.", name(member)));
        }
    }
    news
}

impl GroupPanel {
    pub fn new(
        commands: mpsc::UnboundedSender<SocialCommand>,
        picked: mpsc::UnboundedSender<Picked>,
        joining: mpsc::UnboundedSender<Joining>,
    ) -> Self {
        Self {
            group: None,
            me: None,
            commands,
            picked,
            joining,
            rival: None,
        }
    }

    /// Whether somebody else can be invited.
    pub fn has_room(&self) -> bool {
        let group = self.group.as_ref();
        group.is_some_and(|group| group.members.len() < GROUP_LIMIT)
    }

    /// Take in what the server tells. Returns what the player should hear about.
    pub fn apply(&mut self, update: &SocialUpdate) -> Vec<String> {
        match update {
            SocialUpdate::Me(me) => self.me = Some(me.number),
            SocialUpdate::Group(group) => {
                let news = news(self.group.as_ref(), group, self.me);
                self.group = Some(group.clone());
                return news;
            }
            SocialUpdate::Event(SocialEvent {
                event: Some(Event::SparAsked(asked)),
            }) => {
                let by = asked.by.clone().unwrap_or_default();
                let news = format!("{} asks you to spar.", by.name);
                self.rival = Some((by, asked.battle_id, Instant::now()));
                return vec![news];
            }
            _ => {}
        }
        Vec::new()
    }

    fn member(&self, member: &GroupMember, cx: &mut Context<Self>) -> impl IntoElement {
        let at = member.location.as_ref();
        let cell = at.and_then(|at| at.cell.as_ref());
        let who = (number(member), name(member).to_string());
        let cell = cell.map(|cell| Coord::new(cell.x, cell.y));
        let here = at.is_some();
        let color = if here { theme::TEXT } else { theme::MUTED };
        div()
            .id(("member", who.0 as usize))
            .px_2()
            .py_1()
            .rounded_xs()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme::PANEL)))
            .text_color(rgb(color))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(theme::title(who.1.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::GOLD))
                            .child(format!("Level {}", member.level)),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::MUTED))
                    .child(whereabouts(at)),
            )
            .on_click(cx.listener(move |panel, event: &gpui::ClickEvent, _, _| {
                let _ = panel.picked.send(Picked {
                    number: who.0,
                    name: who.1.clone().into(),
                    cell,
                    here,
                    at: event.position(),
                });
            }))
    }

    /// A friend whose battle waits for the player.
    fn call(&self, member: &GroupMember, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let at = member.location.as_ref().and_then(|at| at.cell.as_ref());
        let joining = Joining {
            name: name(member).into(),
            cell: at.map(|cell| Coord::new(cell.x, cell.y)),
            battle: member.call.clone()?,
            spar: false,
        };
        Some(
            theme::night()
                .occlude()
                .border_color(rgb(theme::GOLD))
                .p_2()
                .flex()
                .flex_col()
                .gap_2()
                .text_sm()
                .child(format!("{} waits for you in a duel.", joining.name))
                .child(
                    theme::primary("join-duel", "Join the duel")
                        .px_2()
                        .py_1()
                        .on_click(cx.listener(move |panel, _, _, _| {
                            let _ = panel.joining.send(joining.clone());
                        })),
                ),
        )
    }

    /// Whoever asks the player to spar, while they still wait.
    fn challenge(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (by, battle_id, since) = self.rival.clone()?;
        let left = SPAR_WAITS.checked_sub(since.elapsed())?.as_secs();
        let joining = Joining {
            name: by.name.clone(),
            cell: None,
            battle: BattleCall {
                battle_id,
                ..Default::default()
            },
            spar: true,
        };
        let accept = cx.listener(move |panel, _: &gpui::ClickEvent, _, _| {
            panel.rival = None;
            let _ = panel.joining.send(joining.clone());
        });
        let decline = cx.listener(move |panel, _: &gpui::ClickEvent, _, cx| {
            panel.rival = None;
            let _ = panel.commands.send(SocialCommand::DeclineSpar(battle_id));
            cx.notify();
        });
        let button = |button: gpui::Stateful<gpui::Div>| button.flex_1().px_2().py_1();
        Some(
            theme::night()
                .occlude()
                .border_color(rgb(theme::GOLD))
                .p_2()
                .flex()
                .flex_col()
                .gap_2()
                .text_sm()
                .child(format!("{} asks you to spar. ({left} s)", by.name))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(button(theme::primary("spar", "Accept")).on_click(accept))
                        .child(
                            button(theme::secondary("decline-spar", "Decline")).on_click(decline),
                        ),
                ),
        )
    }

    fn invitation(&self, host: &Player, cx: &mut Context<Self>) -> impl IntoElement {
        let from = host.number;
        let id = from as usize;
        let [join, decline] = [true, false].map(|accept| {
            cx.listener(move |panel, _: &gpui::ClickEvent, _, _| {
                let _ = panel.commands.send(SocialCommand::Answer(from, accept));
            })
        });
        theme::night()
            .occlude()
            .border_color(rgb(theme::GOLD))
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .child(format!("{} asks you to join their group.", host.name))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        theme::primary(("join", id), "Join")
                            .flex_1()
                            .px_2()
                            .py_1()
                            .on_click(join),
                    )
                    .child(
                        theme::secondary(("decline", id), "Decline")
                            .flex_1()
                            .px_2()
                            .py_1()
                            .on_click(decline),
                    ),
            )
    }
}

impl Render for GroupPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let group = self.group.clone().unwrap_or_default();
        let others: Vec<_> = group
            .members
            .iter()
            .filter(|member| self.me != Some(number(member)))
            .map(|member| self.member(member, cx).into_any_element())
            .collect();
        let calls: Vec<_> = group
            .members
            .iter()
            .filter(|member| self.me != Some(number(member)))
            .filter_map(|member| Some(self.call(member, cx)?.into_any_element()))
            .collect();
        let invitations: Vec<_> = group
            .invitations
            .iter()
            .map(|host| self.invitation(host, cx).into_any_element())
            .collect();
        let challenge = self.challenge(cx);
        let leave = div()
            .id("leave-group")
            .text_xs()
            .text_color(rgb(theme::MUTED))
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(theme::TEXT)))
            .child("Leave")
            .on_click(cx.listener(|panel, _, _, _| {
                let _ = panel.commands.send(SocialCommand::LeaveGroup);
            }));
        let members = (!others.is_empty()).then(|| {
            theme::night()
                .occlude()
                .p_1()
                .child(
                    div()
                        .px_2()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(theme::MUTED))
                                .child("Your group"),
                        )
                        .child(leave),
                )
                .children(others)
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .min_w(px(0.0))
            .children(members)
            .children(calls)
            .children(challenge)
            .children(invitations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(number: u64, name: &str) -> Player {
        Player {
            number,
            name: name.into(),
        }
    }

    fn group(members: &[(u64, &str)], invitations: &[(u64, &str)]) -> Group {
        let member = |(number, name): &(u64, &str)| GroupMember {
            player: Some(player(*number, name)),
            level: 1,
            location: None,
            call: None,
        };
        Group {
            members: members.iter().map(member).collect(),
            invitations: invitations
                .iter()
                .map(|(n, name)| player(*n, name))
                .collect(),
        }
    }

    #[test]
    fn the_player_hears_what_changed_in_the_group() {
        let (alone, asked) = (group(&[], &[]), group(&[], &[(2, "Ann")]));
        let both = group(&[(2, "Ann"), (1, "Me")], &[]);
        let me = Some(1);
        assert!(news(None, &both, me).is_empty(), "an old group is no news");
        assert_eq!(
            news(Some(&alone), &asked, me),
            ["Ann asks you to join their group."]
        );
        assert!(news(Some(&asked), &asked, me).is_empty());
        let joined = news(Some(&asked), &both, me);
        assert_eq!(joined.len(), 1);
        assert!(joined[0].starts_with("Ann is in your group now."));
        assert_eq!(
            news(Some(&both), &alone, me),
            ["You are not in a group any more."]
        );
        let mut called = both.clone();
        called.members[0].call = Some(BattleCall::default());
        assert_eq!(
            news(Some(&both), &called, me),
            ["Ann waits for you in a duel."]
        );
        assert!(news(Some(&called), &called, me).is_empty());
    }

    #[test]
    fn there_is_room_for_one_other_player() {
        let (commands, _) = mpsc::unbounded_channel();
        let (picked, _) = mpsc::unbounded_channel();
        let (joining, _) = mpsc::unbounded_channel();
        let mut panel = GroupPanel::new(commands, picked, joining);
        assert!(!panel.has_room(), "not before the server has answered");
        panel.apply(&SocialUpdate::Group(group(&[], &[])));
        assert!(panel.has_room());
        panel.apply(&SocialUpdate::Group(group(&[(1, "Me"), (2, "Ann")], &[])));
        assert!(!panel.has_room());
    }
}
