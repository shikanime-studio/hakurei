//! Root view: window chrome + screen state machine. Composition root wiring
//! (channels, net task) lives in main.rs; each screen is its own module.

use tokio::sync::mpsc;

use crate::auth::{AuthConfig, Session};
use crate::auth_screen::AuthScreen;
use crate::battle_view::BattleScreen;
use crate::char_select::CharSelect;
use crate::deck::DeckScreen;
use crate::net::{Command, ProjectionUpdate};

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};

/// The gpui-side screen state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Login,
    CharacterSelect,
    World,
    Battle,
}

impl Screen {
    fn title(self) -> &'static str {
        match self {
            Screen::Login => "Login (real UI in #429)",
            Screen::CharacterSelect => "Character select (real UI in #430)",
            Screen::World => "Deck / world hub (real UI in #431)",
            Screen::Battle => "Battle (canvas in #432, HUD in #433)",
        }
    }

    pub fn next(self) -> Screen {
        match self {
            Screen::Login => Screen::CharacterSelect,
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
    /// Confirmed deck waiting for the net task to join with.
    pub pending_join: Option<crate::net::JoinRequest>,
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
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let next = self.screen.next();
        let this = self.this.clone();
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
            .child(body)
            .child(if matches!(self.screen, Screen::Login | Screen::CharacterSelect | Screen::World) {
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
            })
    }
}
