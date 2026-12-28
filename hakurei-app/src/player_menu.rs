//! What the player can do with another player: the menu that opens where they
//! click them.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    SharedString, StatefulInteractiveElement, Styled, anchored, deferred, div, px, rgb,
};
use hakurei_core::world::grid::Coord;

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

impl Shell {
    pub fn player_picked(&mut self, player: Picked, _: &mut Context<Self>) {
        self.picked = Some(player);
    }

    /// The open menu, if there is one.
    pub fn player_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let player = self.picked.clone()?;
        let item = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_xs()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme::PANEL)))
                .child(label)
        };
        let name = player.name.clone();
        let whisper = player.here.then(|| {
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
        let friend = item("friend", label).on_click(cx.listener(move |shell, _, _, cx| {
            shell.picked = None;
            let _ = shell.social_tx.send(match known {
                true => SocialCommand::RemoveFriend(number),
                false => SocialCommand::AskFriend(name.clone()),
            });
            cx.notify();
        }));
        let name = player.name.to_string();
        let can_invite = player.here && self.group_view.read(cx).has_room();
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
            .children(whisper)
            .children(invite)
            .children(walk)
            .child(friend)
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
