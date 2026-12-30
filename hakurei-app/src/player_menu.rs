//! What the player can do with another player: the menu that opens where they
//! click them.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    SharedString, StatefulInteractiveElement, Styled, anchored, deferred, div, px, rgb,
};
use hakurei_client::world::{Feature, GuildRank};
use hakurei_core::world::grid::Coord;

use crate::guild::Sure;
use crate::shell::{Screen, Shell};
use crate::social_link::SocialCommand;
use crate::theme;

/// Another player whom the player clicked.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub number: u64,
    pub name: SharedString,
    /// Where they stand, if that is known.
    pub cell: Option<Coord>,
    /// Whether they are in the game.
    pub here: bool,
    /// Where in the window the click was.
    pub at: Point<Pixels>,
}

fn item(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_xs()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(theme::PANEL)))
        .child(label)
}

impl Shell {
    pub fn player_picked(&mut self, player: Picked, cx: &mut Context<Self>) {
        self.guild_view.update(cx, |guild, _| guild.sure = None);
        self.sure_block = false;
        self.picked = Some(player);
    }

    /// What the player can do with somebody in the guild, or about inviting them.
    fn guild_menu(&self, player: &Picked, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let guild = self.guild_view.read(cx);
        let number = player.number;
        let sure = guild.sure == Some(Sure::HandOver(number));
        let rank = |rank| SocialCommand::SetGuildRank(number, rank);
        let mut choices = Vec::new();
        if guild.can_invite(number) {
            let invite = SocialCommand::InviteToGuild(player.name.to_string());
            choices.push(("guild-invite", "Invite to the guild", Some(invite)));
        }
        if let Some((own, theirs)) = guild.above(number) {
            if own == GuildRank::Leader {
                choices.push(match theirs {
                    GuildRank::Officer => (
                        "guild-rank",
                        "Make a plain member",
                        Some(rank(GuildRank::Member)),
                    ),
                    _ => (
                        "guild-rank",
                        "Make an officer",
                        Some(rank(GuildRank::Officer)),
                    ),
                });
                choices.push(match sure {
                    true => (
                        "guild-lead",
                        "Really hand over?",
                        Some(rank(GuildRank::Leader)),
                    ),
                    false => ("guild-lead", "Hand over the guild", None),
                });
            }
            let remove = SocialCommand::RemoveFromGuild(number);
            choices.push(("guild-remove", "Remove from the guild", Some(remove)));
        }
        let choice = |(id, label, command): (&'static str, &'static str, Option<_>)| {
            let clicked = cx.listener(move |shell: &mut Self, _, _, cx| {
                match command.clone() {
                    Some(command) => {
                        shell.picked = None;
                        let _ = shell.social_tx.send(command);
                    }
                    None => shell
                        .guild_view
                        .update(cx, |guild, _| guild.sure = Some(Sure::HandOver(number))),
                }
                cx.notify();
            });
            item(id, label).on_click(clicked).into_any_element()
        };
        choices.into_iter().map(choice).collect()
    }

    /// The open menu, if there is one.
    pub fn player_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let player = self.picked.clone()?;
        let name = player.name.clone();
        let whisper = (player.here && self.has(Feature::Chat)).then(|| {
            item("whisper", "Whisper").on_click(cx.listener(move |shell, _, window, cx| {
                shell.picked = None;
                shell.close_window(cx);
                shell
                    .chat_view
                    .update(cx, |chat, cx| chat.whisper_to(&name, window, cx));
                cx.notify();
            }))
        });
        let name = player.name.to_string();
        let number = player.number;
        let known = self.friends_view.read(cx).knows(number);
        let label = match known {
            true => "Remove from friends",
            false => "Ask to be friends",
        };
        let friend = (known || self.has(Feature::Friends)).then(|| {
            item("friend", label).on_click(cx.listener(move |shell, _, _, cx| {
                shell.picked = None;
                let _ = shell.social_tx.send(match known {
                    true => SocialCommand::RemoveFriend(number),
                    false => SocialCommand::AskFriend(name.clone()),
                });
                cx.notify();
            }))
        });
        let name = player.name.to_string();
        let can_invite =
            player.here && self.has(Feature::Groups) && self.group_view.read(cx).has_room();
        let invite = can_invite.then(|| {
            item("invite", "Invite to a group").on_click(cx.listener(move |shell, _, _, cx| {
                shell.picked = None;
                let _ = shell.social_tx.send(SocialCommand::Invite(name.clone()));
                cx.notify();
            }))
        });
        let walk = player
            .cell
            .filter(|_| self.screen == Screen::World)
            .map(|cell| {
                item("walk", "Walk to them").on_click(cx.listener(move |shell, _, _, cx| {
                    shell.picked = None;
                    shell.zone_view.update(cx, |zone, cx| {
                        zone.walk_up_to(cell);
                        cx.notify();
                    });
                    cx.notify();
                }))
            });
        let name = player.name.to_string();
        let can_trade = player.here && self.has(Feature::Trading) && self.screen == Screen::World;
        let trade = can_trade.then(|| {
            item("trade", "Trade").on_click(cx.listener(move |shell, _, _, cx| {
                shell.picked = None;
                let _ = shell.social_tx.send(SocialCommand::AskTrade(name.clone()));
                cx.notify();
            }))
        });
        let name = player.name.to_string();
        // Only somebody on the map is near enough.
        let near = player.cell.is_some() && player.here;
        let can_spar = near && self.has(Feature::Sparring) && self.screen == Screen::World;
        let spar = can_spar.then(|| {
            item("spar", "Ask to spar").on_click(cx.listener(move |shell, _, _, cx| {
                shell.spar(number, &name, cx);
                cx.notify();
            }))
        });
        let guild = match self.has(Feature::Guilds) {
            true => self.guild_menu(&player, cx),
            false => Vec::new(),
        };
        let blocked = self.friends_view.read(cx).blocks(number);
        let can_block = blocked || self.has(Feature::Blocking);
        let block = can_block.then(|| {
            let label = match (blocked, self.sure_block) {
                (true, _) => "Unblock",
                (false, false) => "Block",
                (false, true) => "Really block?",
            };
            item("block", label).on_click(cx.listener(move |shell, _, _, cx| {
                // It also ends a friendship, a group and a trade.
                if !blocked && !shell.sure_block {
                    shell.sure_block = true;
                    return cx.notify();
                }
                shell.picked = None;
                let _ = shell.social_tx.send(match blocked {
                    true => SocialCommand::Unblock(number),
                    false => SocialCommand::Block(number),
                });
                cx.notify();
            }))
        });
        let name = player.name.to_string();
        let report = (self.has(Feature::Reports) && self.screen == Screen::World).then(|| {
            item("report", "Report").on_click(cx.listener(move |shell, _, _, cx| {
                shell.report(number, name.clone(), cx);
            }))
        });
        // The server refuses to send anything to somebody the player blocks.
        let reach = |choice: Option<_>| choice.filter(|_| !blocked);
        let menu = theme::night()
            .id("player-menu")
            .occlude()
            .shadow_lg()
            .min_w(px(170.0))
            .p_1()
            .flex()
            .flex_col()
            .text_sm()
            .child(
                theme::title(player.name)
                    .px_3()
                    .py_1()
                    .text_base()
                    .text_color(rgb(theme::GOLD)),
            )
            .children(reach(whisper))
            .children(reach(invite))
            .children(walk)
            .children(reach(trade))
            .children(reach(spar))
            .children(reach(friend))
            .children(guild)
            .children(block)
            .children(report)
            .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                shell.picked = None;
                cx.notify();
            }));
        let menu = anchored()
            .position(player.at)
            .snap_to_window_with_margin(px(8.0))
            .child(menu);
        Some(deferred(menu).into_any_element())
    }
}
