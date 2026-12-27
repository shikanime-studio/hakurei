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
use crate::theme;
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
    fn render(&mut self, window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        crate::art::set_scale(window.scale_factor());
        let this = self.this.clone();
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
                        .text_color(gpui::rgb(theme::FOE))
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
                .child(self.zone_view.clone())
                .child(self.deck_view.clone())
                .into_any_element(),
            Screen::Battle => gpui::div()
                .size_full()
                .child(self.battle_view.clone())
                .into_any_element(),
            Screen::Prelude => gpui::div()
                .size_full()
                .child(self.prelude_view.clone())
                .into_any_element(),
        };
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .font_family(theme::BODY)
            .bg(gpui::rgb(theme::NIGHT))
            .text_color(gpui::rgb(theme::TEXT))
            .child(body)
            .child(
                // Last, so that it stays above every screen's backdrop.
                gpui::div()
                    .id("help-toggle")
                    .occlude()
                    .absolute()
                    .top_3()
                    .right_3()
                    .size(gpui::px(34.0))
                    .rounded_full()
                    .bg(gpui::rgb(theme::PAPER))
                    .border_2()
                    .border_color(gpui::rgb(theme::PAPER_EDGE))
                    .hover(|s| s.border_color(gpui::rgb(theme::GOLD)))
                    .text_color(gpui::rgb(theme::SUMI))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(theme::title("?"))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = &this_toggle {
                            let _ = this.update(cx, |shell, cx| {
                                shell.show_help = !shell.show_help;
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(if show_help {
                help_overlay(this)
            } else {
                gpui::div().into_any_element()
            })
    }
}

/// How-to-play overlay (shown by the ? button).
fn help_overlay(this: Option<WeakEntity<Shell>>) -> gpui::AnyElement {
    const STEPS: &[(&str, &str)] = &[
        (
            "Declare",
            "Pick a character, then the spell cards they may use in this duel.",
        ),
        (
            "Move",
            "On your turn, click a blue cell to walk there. Each step costs one MP.",
        ),
        (
            "Cast",
            "Click a card in your hand, then a red cell. Orange cells are the ones it will hit. \
             Casting costs AP.",
        ),
        (
            "End turn",
            "AP and MP come back on your next turn, so spend what is useful.",
        ),
        ("Win", "Bring every opponent to 0 HP."),
    ];
    let steps = STEPS.iter().map(|(name, text)| {
        gpui::div()
            .flex()
            .gap_4()
            .child(
                theme::title(*name)
                    .w(gpui::px(84.0))
                    .flex_none()
                    .text_color(gpui::rgb(theme::VERMILION)),
            )
            .child(gpui::div().flex_1().min_w_0().child(*text))
    });
    gpui::div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(gpui::rgba(theme::NIGHT << 8 | 0xc8))
        .flex()
        .items_center()
        .justify_center()
        .child(
            theme::paper()
                .border_color(gpui::rgb(theme::VERMILION))
                .w(gpui::px(560.0))
                .p_8()
                .flex()
                .flex_col()
                .gap_4()
                .child(theme::title("How to duel").text_3xl())
                .children(steps)
                .child(gpui::div().mt_2().flex().child(
                    theme::primary("help-close", "Got it").on_click(move |_, _, cx| {
                        if let Some(this) = &this {
                            let _ = this.update(cx, |shell, cx| {
                                shell.show_help = false;
                                cx.notify();
                            });
                        }
                    }),
                )),
        )
        .into_any_element()
}
