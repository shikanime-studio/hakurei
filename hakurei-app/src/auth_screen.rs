//! gpui login screen (#429 — port of the old Bevy auth screen).
//!
//! The OIDC flow itself lives in the framework-free `auth` module; this view
//! only presents status/error and starts the login task. Outcomes travel over
//! `login_tx` and the shell advances the screen state machine on success.

use gpui::{
    Context, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, WeakEntity,
    div, px, relative, rgb,
};
use tokio::sync::mpsc;

use hakurei_login::{AuthConfig, Session};

use crate::{art, theme};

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
                let res = hakurei_login::login_with_opener(&cfg, |url| {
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
        let sign_in = if self.in_flight {
            theme::primary_disabled("sign-in", "Signing in…")
        } else {
            theme::primary("sign-in", "Sign in").on_click(move |_, _, cx| {
                if let Some(this) = &this {
                    let _ = this.update(cx, |screen, cx| screen.start_login(cx));
                }
            })
        };
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .text_color(rgb(theme::TEXT))
            .children(art::backdrop_layer("title"))
            .child(theme::shade(270.0, 0xf0, 0x00).w(relative(0.62)))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(88.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        theme::paper()
                            .border_color(rgb(theme::VERMILION))
                            .w(px(400.0))
                            .p_8()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(theme::title("Cross the barrier").text_3xl())
                            .child(self.status.clone())
                            .children(self.error.as_ref().map(|err| {
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme::VERMILION))
                                    .child(format!("Sign-in failed: {err}"))
                            }))
                            .child(div().flex().child(sign_in)),
                    ),
            )
            .child(theme::fan_work_note().absolute().bottom_4().left(px(88.0)))
    }
}
