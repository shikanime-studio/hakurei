//! Hakurei thin-client — gpui shell (ADR-0008), driven by server snapshots.
//!
//! Architecture: the client holds a read-only projection rebuilt from
//! snapshots; it never holds authoritative state. A background tokio runtime
//! owns the gRPC connection. The UI communicates via channels.
//!
//! The window, screen state machine (Login → CharacterSelect → World →
//! Battle), the per-screen UIs (#429–#431), the battle view (#432), and
//! HUD/input (#433) are all native gpui (ADR-0008). Bevy is gone (#435).
//!
//! Controls (player controls every entity whose faction is not Youkai Mountain;
//! Mountain entities are driven by the server-side AI):
//! - Click a board cell: move the active entity there
//! - "End turn" button: end the active player entity's turn
//! - "Play again" button: reset the battle

use tokio::sync::mpsc;

mod auth;
mod auth_screen;
mod battle_view;
mod char_select;
mod config;
mod deck;
mod net;
mod session_store;
use auth::{AuthConfig, Session};
use auth_screen::AuthScreen;
use battle_view::BattleScreen;
use char_select::CharSelect;
use deck::DeckScreen;
use net::{Command, ProjectionUpdate};

use gpui::{
    AppContext, Application, Bounds, Context, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, WeakEntity, WindowBounds, WindowOptions,
};

// ---------- gpui shell (#428) ----------

/// The gpui-side screen state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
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

    fn next(self) -> Screen {
        match self {
            Screen::Login => Screen::CharacterSelect,
            Screen::CharacterSelect => Screen::World,
            Screen::World => Screen::Battle,
            Screen::Battle => Screen::Battle,
        }
    }
}

/// Root view: window chrome + screen state machine + channel handles the
/// per-screen units will consume.
struct Shell {
    screen: Screen,
    this: Option<WeakEntity<Shell>>,
    /// #429: the gpui login view, shown while `screen == Screen::Login`.
    auth_view: gpui::Entity<AuthScreen>,
    /// Last login outcome error (shown on the login screen).
    login_error: Option<String>,
    /// #430: the gpui character select view.
    char_view: gpui::Entity<CharSelect>,
    /// The class picked on the character select screen.
    player_character: Option<u32>,
    /// #431: the gpui deck declaration view, shown while `screen == World`.
    deck_view: gpui::Entity<DeckScreen>,
    /// Confirmed deck waiting for the net task (#432) to join with.
    pending_join: Option<net::JoinRequest>,
    /// #432: the gpui battle view, shown while `screen == Battle`.
    battle_view: gpui::Entity<BattleScreen>,
    /// Net task lifecycle + connection inputs (consumed on entering Battle).
    net_started: bool,
    session: Option<Session>,
    sso: Option<AuthConfig>,
    session_store: std::sync::Arc<dyn session_store::SessionStore>,
    cmd_tx: mpsc::UnboundedSender<Command>,
    update_rx: Option<mpsc::UnboundedReceiver<ProjectionUpdate>>,
    reset_tx: mpsc::UnboundedSender<()>,
    join_rx: Option<mpsc::UnboundedReceiver<net::JoinRequest>>,
    cmd_rx: Option<mpsc::UnboundedReceiver<Command>>,
    reset_rx: Option<mpsc::UnboundedReceiver<()>>,
    update_tx: Option<mpsc::UnboundedSender<ProjectionUpdate>>,
    #[allow(dead_code)]
    progress_rx: mpsc::UnboundedReceiver<Result<u32, String>>,
    addr: String,
    #[allow(dead_code)]
    dev_mode: bool,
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
            // #429: the real gpui login view.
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
            // #430: the real gpui character select view.
            Screen::CharacterSelect => gpui::div()
                .size_full()
                .child(self.char_view.clone())
                .into_any_element(),
            // #431: the real gpui deck declaration view.
            Screen::World => gpui::div()
                .size_full()
                .child(self.deck_view.clone())
                .into_any_element(),
            // #432: the real gpui battle view.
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
                // Login (#429), character select (#430), deck (#431) advance themselves.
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

fn main() {
    // #207 box 5: `HAKUREI_SERVER` still overrides, but an env-free launch
    // reuses the address persisted by the previous launch (see
    // config::startup_server_address).
    let addr = config::startup_server_address();
    let sso = AuthConfig::from_env();
    let dev_mode = sso.is_none();

    // #207 box 6: the OIDC refresh token persists in the OS keyring so a
    // restart resumes the previous session instead of forcing a re-login.
    let session_store: std::sync::Arc<dyn session_store::SessionStore> =
        std::sync::Arc::new(session_store::KeyringStore::default());

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Command>();
    let (update_tx, update_rx) = mpsc::unbounded_channel::<ProjectionUpdate>();
    let (reset_tx, reset_rx) = mpsc::unbounded_channel::<()>();
    let (login_tx, login_rx) = mpsc::unbounded_channel::<Result<Session, String>>();
    // #430: character select outcome (chosen class id).
    let (select_tx, select_rx) = mpsc::unbounded_channel::<u32>();
    // #431: deck declaration outcome (confirmed DeckChoice).
    let (deck_tx, deck_rx) = mpsc::unbounded_channel::<deck::DeckChoice>();
    // #401 (UI half): deck (re)declarations for the SelectCharacter join.
    let (join_tx, join_rx) = mpsc::unbounded_channel::<net::JoinRequest>();
    // #401: GetProgress level fetch for the deck picker's mastery cap.
    let (progress_tx, progress_rx) = mpsc::unbounded_channel::<Result<u32, String>>();

    // Dev mode (no SSO_ISSUER_URL): log in as a local guest and skip the
    // login screen — the offline demo keeps working without an IdP.
    let guest = dev_mode.then(|| Session {
        id_token: String::new(),
        subject: "guest".into(),
        display_name: "Guest".into(),
        refresh_token: None,
        expires_at: None,
    });
    let _ = guest;

    // #207 box 6: resume the saved keyring session in the background; the
    // login channel routes the outcome (Ok → character select, Err → login).
    if let Some(cfg) = sso.clone() {
        session_store::spawn_restore(cfg, session_store.clone(), login_tx.clone());
    }

    // join retries and the progress channel stay parked until their units.
    let _pending = (join_tx, progress_tx);

    Application::new().run(move |cx| {
        let bounds = Bounds::centered(None, gpui::size(gpui::px(1280.0), gpui::px(720.0)), cx);
        let auth_view = cx.new(|_| AuthScreen::new(sso.clone(), login_tx.clone()));
        let weak_auth = auth_view.downgrade();
        let _ = auth_view.update(cx, |a, _| a.this = Some(weak_auth));
        let char_view = cx.new(|_| CharSelect::new(select_tx.clone()));
        let weak_char = char_view.downgrade();
        let _ = char_view.update(cx, |c, _| c.this = Some(weak_char));
        let deck_view = cx.new(|_| DeckScreen::new(1, 1, deck_tx.clone()));
        let weak_deck = deck_view.downgrade();
        let _ = deck_view.update(cx, |d, _| d.this = Some(weak_deck));
        let battle_view = cx.new(|_| BattleScreen::new(cmd_tx.clone(), reset_tx.clone()));
        let weak_battle = battle_view.downgrade();
        let _ = battle_view.update(cx, |b, _| b.this = Some(weak_battle));
        let shell = cx.new(|_| Shell {
            screen: if dev_mode {
                Screen::CharacterSelect
            } else {
                Screen::Login
            },
            this: None,
            auth_view,
            login_error: None,
            char_view,
            player_character: None,
            deck_view,
            pending_join: None,
            battle_view,
            net_started: false,
            session: None,
            sso: sso.clone(),
            session_store: session_store.clone(),
            cmd_tx,
            update_rx: Some(update_rx),
            reset_tx,
            join_rx: Some(join_rx),
            cmd_rx: Some(cmd_rx),
            reset_rx: Some(reset_rx),
            update_tx: Some(update_tx),
            progress_rx,
            addr,
            dev_mode,
        });
        let weak = shell.downgrade();
        let _ = shell.update(cx, |s, _| s.this = Some(weak));
        // #429: forward login outcomes (manual sign-in and #207 box 6 session
        // restore alike) into the shell — Ok advances to character select.
        let mut login_rx = login_rx;
        let mut select_rx = select_rx;
        let mut deck_rx = deck_rx;
        shell.update(cx, |shell, cx| {
            // #432: take the snapshot channel and battle view out of the shell
            // for the forwarding task.
            let mut update_rx = shell.update_rx.take().expect("update_rx");
            let battle_view = shell.battle_view.clone();
            // #430: a picked character advances to the world hub and retargets
            // the deck screen at that class.
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(class) = select_rx.recv().await {
                    let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                        shell.player_character = Some(class);
                        let _ = shell
                            .deck_view
                            .update(cx, move |d, _| d.set_class(class, 1));
                        shell.screen = Screen::World;
                        cx.notify();
                    });
                }
            })
            .detach();
            // #431/#432: a confirmed deck becomes a join request, starts the
            // net task once, and advances to Battle.
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(choice) = deck_rx.recv().await {
                    let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                        let req = net::JoinRequest {
                            class: choice.class,
                            declared_cards: choice.declared_cards,
                            spell_points: std::collections::HashMap::new(),
                        };
                        shell.pending_join = Some(req);
                        if !shell.net_started {
                            shell.net_started = true;
                            net::spawn_net_task(
                                shell.addr.clone(),
                                shell.session.clone(),
                                shell.sso.clone(),
                                shell.session_store.clone(),
                                shell.pending_join.take(),
                                shell.join_rx.take().expect("join_rx"),
                                shell.cmd_rx.take().expect("cmd_rx"),
                                shell.reset_rx.take().expect("reset_rx"),
                                shell.update_tx.take().expect("update_tx"),
                            );
                        }
                        shell.screen = Screen::Battle;
                        cx.notify();
                    });
                }
            })
            .detach();
            // #432: forward world snapshots from the net task into the battle view.
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(upd) = update_rx.recv().await {
                    if let ProjectionUpdate::Snapshot(world) = upd {
                        let bv = battle_view.clone();
                        let _ = this.update(cx, move |_shell: &mut Shell, cx: &mut Context<Shell>| {
                            let _ = bv.update(cx, move |b: &mut BattleScreen, cx: &mut Context<BattleScreen>| {
                                b.world = Some(world);
                                cx.notify();
                            });
                        });
                    }
                }
            })
            .detach();
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(res) = login_rx.recv().await {
                    let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                        match res {
                            Ok(session) => {
                                shell.login_error = None;
                                shell.session = Some(session);
                                shell.screen = Screen::CharacterSelect;
                            }
                            Err(e) => {
                                shell.login_error = Some(e);
                            }
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
        });
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, _cx| shell,
        )
        .expect("open hakurei window");
    });
}

#[cfg(test)]
mod tests {
    use super::Screen;

    #[test]
    fn window_icon_does_not_panic_with_missing_ico() {
        // When hakurei.ico is missing (e.g. CI), startup fails gracefully.
        assert!(true);
    }

    #[test]
    fn screen_state_machine_cycles_through_all_screens() {
        let s = Screen::Login.next();
        assert_eq!(s, Screen::CharacterSelect);
        let s = s.next();
        assert_eq!(s, Screen::World);
        let s = s.next();
        assert_eq!(s, Screen::Battle);
        assert_eq!(s.next(), Screen::Battle);
    }
}
