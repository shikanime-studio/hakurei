//! Root view: window chrome + screen state machine. Composition root wiring
//! (channels, net task) lives in main.rs; each screen is its own module.

use tokio::sync::mpsc;

use crate::auth::{AuthConfig, Session};
use crate::auth_screen::AuthScreen;
use crate::battle_view::BattleScreen;
use crate::char_select::CharSelect;
use crate::deck::DeckScreen;
use crate::net::{Command, ProjectionUpdate};
use crate::prelude::Prelude;
use crate::story_view::StoryView;
use crate::zone_map::ZoneMap;

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};

/// The gpui-side screen state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Prelude,
    Login,
    CharacterSelect,
    World,
    Battle,
}

impl Screen {
    fn title(self) -> &'static str {
        match self {
            Screen::Prelude => "Prelude",
            Screen::Login => "Login (real UI in #429)",
            Screen::CharacterSelect => "Character select (real UI in #430)",
            Screen::World => "World hub — zone map + deck (real UI in #431)",
            Screen::Battle => "Battle (canvas in #432, HUD in #433)",
        }
    }

    pub fn next(self) -> Screen {
        match self {
            Screen::Prelude => Screen::CharacterSelect,
            Screen::Login => Screen::Prelude,
            Screen::CharacterSelect => Screen::World,
            Screen::World => Screen::Battle,
            Screen::Battle => Screen::Battle,
        }
    }
}

/// Root view: holds the per-screen views plus the channel handles the
/// forwarding tasks in main.rs consume.
pub struct Shell {
    pub screen: Screen,
    pub this: Option<WeakEntity<Shell>>,
    /// Help overlay visible (? button top-right toggles it).
    pub show_help: bool,
    /// The prelude (intro story) view, shown while `screen == Screen::Prelude`.
    pub prelude_view: gpui::Entity<Prelude>,
    /// The zone map view, shown on the world hub above the deck picker.
    pub zone_view: gpui::Entity<ZoneMap>,
    /// The quest line on the world hub, and the dialogue over any screen.
    pub story_view: gpui::Entity<StoryView>,
    /// Channels of the story task (taken when it starts).
    pub story_net: Option<crate::story_view::StoryNet>,
    /// Current zone id (from the overworld task).
    pub zone: Option<String>,
    /// Overworld task lifecycle + channels (taken when it starts).
    pub ow_started: bool,
    pub travel_rx: Option<mpsc::UnboundedReceiver<String>>,
    pub ow_tx: Option<mpsc::UnboundedSender<ProjectionUpdate>>,
    /// The gpui login view, shown while `screen == Screen::Login`.
    pub auth_view: gpui::Entity<AuthScreen>,
    /// Last login outcome error (shown on the login screen).
    pub login_error: Option<String>,
    /// The gpui character select view.
    pub char_view: gpui::Entity<CharSelect>,
    /// The class picked on the character select screen.
    pub player_character: Option<u32>,
    /// The gpui deck declaration view, shown while `screen == World`.
    pub deck_view: gpui::Entity<DeckScreen>,
    /// The gpui battle view, shown while `screen == Battle`.
    pub battle_view: gpui::Entity<BattleScreen>,
    /// Net task lifecycle + connection inputs (consumed on entering Battle).
    pub net_started: bool,
    pub session: Option<Session>,
    pub sso: Option<AuthConfig>,
    pub session_store: std::sync::Arc<dyn crate::session_store::SessionStore>,
    pub cmd_tx: mpsc::UnboundedSender<Command>,
    pub update_rx: Option<mpsc::UnboundedReceiver<ProjectionUpdate>>,
    pub reset_tx: mpsc::UnboundedSender<()>,
    pub join_rx: Option<mpsc::UnboundedReceiver<crate::net::JoinRequest>>,
    pub cmd_rx: Option<mpsc::UnboundedReceiver<Command>>,
    pub reset_rx: Option<mpsc::UnboundedReceiver<()>>,
    pub update_tx: Option<mpsc::UnboundedSender<ProjectionUpdate>>,
    #[allow(dead_code)]
    pub progress_rx: mpsc::UnboundedReceiver<Result<u32, String>>,
    pub addr: String,
    #[allow(dead_code)]
    pub dev_mode: bool,
}

impl Render for Shell {
    fn render(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let next = self.screen.next();
        let this = self.this.clone();
        let this_help = this.clone();
        let this_toggle = this.clone();
        let show_help = self.show_help;
        let body: gpui::AnyElement = match self.screen {
            Screen::Login => gpui::div()
                .size_full()
                .flex()
                .flex_col()
                .child(self.auth_view.clone())
                .child(if let Some(err) = &self.login_error {
                    gpui::div()
                        .p_2()
                        .text_sm()
                        .text_color(gpui::rgb(0xff6666))
                        .child(format!("Session restore failed: {err}"))
                        .into_any_element()
                } else {
                    gpui::div().into_any_element()
                })
                .into_any_element(),
            Screen::CharacterSelect => gpui::div()
                .size_full()
                .child(self.char_view.clone())
                .into_any_element(),
            Screen::World => gpui::div()
                .size_full()
                .flex()
                .flex_col()
                .child(crate::story_view::goal_line(&self.story_view, cx))
                .child(self.zone_view.clone())
                .child(self.deck_view.clone())
                .into_any_element(),
            Screen::Battle => gpui::div()
                .size_full()
                .child(self.battle_view.clone())
                .into_any_element(),
            screen => gpui::div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    gpui::div()
                        .p_4()
                        .text_xl()
                        .child(format!("Hakurei — {}", screen.title())),
                )
                .into_any_element(),
        };
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .bg(gpui::rgb(0x191b1f))
            .text_color(gpui::rgb(0xf0f0f0))
            .child(
                // ? button, top-right, always available.
                gpui::div()
                    .id("help-toggle")
                    .absolute()
                    .top_2()
                    .right_2()
                    .w(gpui::px(32.0))
                    .h(gpui::px(32.0))
                    .border_1()
                    .border_color(gpui::rgb(0x888888))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_sm()
                    .child("?")
                    .on_click(move |_, _, cx| {
                        if let Some(this) = this_toggle.clone() {
                            let _ = this.update(cx, move |shell, cx| {
                                shell.show_help = !shell.show_help;
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(body)
            .child(self.story_view.clone())
            .child(if show_help {
                help_overlay(this_help)
            } else {
                gpui::div().into_any_element()
            })
            .child(
                if matches!(
                    self.screen,
                    Screen::Prelude | Screen::Login | Screen::CharacterSelect | Screen::World
                ) {
                    // Login, character select, deck advance themselves.
                    gpui::div().into_any_element()
                } else {
                    gpui::div()
                        .id("advance-screen")
                        .m_4()
                        .px_4()
                        .py_2()
                        .border_1()
                        .border_color(gpui::rgb(0x888888))
                        .cursor_pointer()
                        .child(if next == self.screen {
                            "Enter battle".to_string()
                        } else {
                            format!("Continue → {:?}", next)
                        })
                        .on_click(move |_, _, cx| {
                            if let Some(this) = this.clone() {
                                let _ = this.update(cx, move |shell, _| shell.screen = next);
                            }
                        })
                        .into_any_element()
                },
            )
    }
}

/// How-to-play overlay (shown by the ? button).
fn help_overlay(this: Option<WeakEntity<Shell>>) -> gpui::AnyElement {
    let lines: &[&str] = &[
        "How to play",
        "",
        "1. Pick a character, then declare a deck of spellcards (click cards to add/remove).",
        "2. In battle, your entity is highlighted in the turn timeline on top.",
        "3. MOVE: click a blue cell — your entity walks there (costs MP).",
        "4. CAST: click a card in your hand at the bottom, then click a red cell — the spell fires there (costs AP). Orange cells are the blast area.",
        "5. Click \"End turn\" when done. The server AI plays its turn.",
        "6. Reduce the enemy entities to 0 HP to win. \"Play again\" restarts.",
    ];
    let children: Vec<gpui::AnyElement> = lines
        .iter()
        .map(|l| {
            gpui::div()
                .text_sm()
                .text_color(if l.is_empty() {
                    gpui::rgb(0x191b1f)
                } else {
                    gpui::rgb(0xf0f0f0)
                })
                .child(l.to_string())
                .into_any_element()
        })
        .collect();
    gpui::div()
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x000000cc))
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::div()
                .w(gpui::px(520.0))
                .p_6()
                .border_1()
                .border_color(gpui::rgb(0x888888))
                .rounded_lg()
                .bg(gpui::rgb(0x1d2026))
                .flex()
                .flex_col()
                .gap_1()
                .children(children)
                .child(
                    gpui::div()
                        .id("help-close")
                        .mt_3()
                        .px_4()
                        .py_2()
                        .border_1()
                        .border_color(gpui::rgb(0x66ccff))
                        .cursor_pointer()
                        .child("Got it")
                        .on_click(move |_, _, cx| {
                            if let Some(this) = this.clone() {
                                let _ = this.update(cx, move |shell, cx| {
                                    shell.show_help = false;
                                    cx.notify();
                                });
                            }
                        }),
                ),
        )
        .into_any_element()
}
