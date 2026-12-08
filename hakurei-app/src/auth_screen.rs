//! gpui login screen (#429 — port of the old Bevy auth screen).
//!
//! The OIDC flow itself lives in the framework-free `auth` module; this view
//! only presents status/error and starts the login task. Outcomes travel over
//! `login_tx` and the shell advances the screen state machine on success.

use gpui::{
    AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, WeakEntity,
};
use tokio::sync::mpsc;

use crate::auth::{self, AuthConfig, Session};

pub struct AuthScreen {
    cfg: Option<AuthConfig>,
    login_tx: mpsc::UnboundedSender<Result<Session, String>>,
    status: String,
    error: Option<String>,
    in_flight: bool,
    pub(crate) this: Option<WeakEntity<AuthScreen>>,
}

impl AuthScreen {
    pub fn new(
        cfg: Option<AuthConfig>,
        login_tx: mpsc::UnboundedSender<Result<Session, String>>,
    ) -> Self {
        let status = if cfg.is_some() {
            "Sign in with your SSO account".to_string()
        } else {
            "Dev mode — guest session".to_string()
        };
        Self {
            cfg,
            login_tx,
            status,
            error: None,
            in_flight: false,
            this: None,
        }
    }

    fn start_login(&mut self, cx: &mut Context<Self>) {
        if self.in_flight {
            return;
        }
        let Some(cfg) = self.cfg.clone() else {
            // Dev mode: no IdP configured, report a guest session immediately.
            let guest = Session {
                id_token: String::new(),
                subject: "guest".into(),
                display_name: "Guest".into(),
                refresh_token: None,
                expires_at: None,
            };
            let _ = self.login_tx.send(Ok(guest));
            return;
        };
        self.in_flight = true;
        self.error = None;
        self.status = "Signing in — complete the flow in your browser…".to_string();
        cx.notify();
        let tx = self.login_tx.clone();
        cx.spawn(
            async move |this: WeakEntity<AuthScreen>, cx: &mut gpui::AsyncApp| {
                let res = auth::login_with_opener(&cfg, |url| {
                    let _ = open::that(url);
                })
                .await;
                let _ = tx.send(res);
                let _ = this.update(
                    cx,
                    |screen: &mut AuthScreen, cx: &mut Context<AuthScreen>| {
                        screen.in_flight = false;
                        cx.notify();
                    },
                );
            },
        )
        .detach();
    }
}

impl Render for AuthScreen {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let this = self.this.clone();
        let button_label = if self.in_flight {
            "Signing in…"
        } else {
            "Sign in"
        };
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(gpui::rgb(0x191b1f))
            .text_color(gpui::rgb(0xf0f0f0))
            .child(gpui::div().text_2xl().child("Hakurei — sign in"))
            .child(
                gpui::div()
                    .text_sm()
                    .text_color(gpui::rgb(0xaaaaaa))
                    .child(self.status.clone()),
            )
            .child(if let Some(err) = &self.error {
                gpui::div()
                    .text_sm()
                    .text_color(gpui::rgb(0xff6666))
                    .child(format!("Sign-in failed: {err}"))
                    .into_any_element()
            } else {
                gpui::div().into_any_element()
            })
            .child(
                gpui::div()
                    .id("sign-in")
                    .px_6()
                    .py_2()
                    .border_1()
                    .border_color(gpui::rgb(0x888888))
                    .cursor_pointer()
                    .child(button_label)
                    .on_click(move |_, _, cx| {
                        if let Some(this) = this.clone() {
                            let _ = this.update(cx, |screen, cx| screen.start_login(cx));
                        }
                    }),
            )
    }
}
