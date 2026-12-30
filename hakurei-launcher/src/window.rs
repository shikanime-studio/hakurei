//! The window of the launcher: a line that says what happens, how far it is, and
//! at most one button.

use std::borrow::Cow;

use gpui::{
    App, AppContext, Application, Bounds, Context, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::FluentBuilder, px, relative, rgb, size,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::session::{self, Shown};
use crate::update::{Launcher, Step};

// The colours of the game: hakurei-app/src/theme.rs.
const NIGHT: u32 = 0x14122a;
const PANEL: u32 = 0x211d3d;
const TEXT: u32 = 0xf6eedf;
const MUTED: u32 = 0xb9b0cc;
const VERMILION: u32 = 0xc5342f;
const GOLD: u32 = 0xf4c95d;

const FONTS: [&[u8]; 2] = [
    include_bytes!("../../hakurei-app/assets/content/fonts/ShipporiMincho-SemiBold.ttf"),
    include_bytes!("../../hakurei-app/assets/content/fonts/ZenKakuGothicNew-Regular.ttf"),
];

struct LauncherWindow {
    shown: Shown,
    press: UnboundedSender<()>,
}

/// What the window says, and its button.
fn words(shown: &Shown) -> (String, Option<&'static str>) {
    let mega = |bytes: u64| bytes / 1_000_000;
    match shown {
        Shown::Step(Step::Looking) => ("Looking for a new version…".into(), None),
        Shown::Step(Step::Downloading { done, size }) => (
            format!("Downloading… {} of {} MB", mega(*done), mega(*size)),
            None,
        ),
        Shown::Step(Step::Starting) | Shown::Done => ("Starting the game…".into(), None),
        Shown::SignIn => ("Sign in to download the game.".into(), Some("Sign in")),
        Shown::SigningIn => (
            "Sign in with your browser, then come back here.".into(),
            Some("Open the browser again"),
        ),
        Shown::Failed(e) => (e.clone(), Some("Try again")),
    }
}

impl Render for LauncherWindow {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (says, button) = words(&self.shown);
        let done = match self.shown {
            Shown::Step(Step::Downloading { done, size }) => Some(done as f32 / size.max(1) as f32),
            _ => None,
        };
        let press = self.press.clone();
        div()
            .size_full()
            .bg(rgb(NIGHT))
            .text_color(rgb(TEXT))
            .font_family("Zen Kaku Gothic New")
            .border_t_4()
            .border_color(rgb(VERMILION))
            .p_8()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .font_family("Shippori Mincho")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_3xl()
                    .child("Hakurei"),
            )
            .child(div().child(says))
            .children(done.map(|done| {
                div()
                    .h(px(6.0))
                    .w_full()
                    .rounded_sm()
                    .bg(rgb(PANEL))
                    .child(div().h_full().w(relative(done)).rounded_sm().bg(rgb(GOLD)))
            }))
            .children(button.map(|label| {
                div().flex().child(
                    div()
                        .id("button")
                        .px_8()
                        .py_2()
                        .rounded_sm()
                        .map(|button| match self.shown {
                            Shown::SigningIn => button.bg(rgb(PANEL)),
                            _ => button.bg(rgb(VERMILION)),
                        })
                        .cursor_pointer()
                        .child(label)
                        .on_click(move |_, _, _| {
                            let _ = press.send(());
                        }),
                )
            }))
            .child(
                div()
                    .absolute()
                    .bottom_4()
                    .left_8()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(
                        "Unofficial fan work based on Touhou Project by ZUN / Team Shanghai Alice",
                    ),
            )
    }
}

/// Do the work beside the window, which gpui needs the main thread for.
fn work(launcher: Launcher, pressed: UnboundedReceiver<()>, shown: UnboundedSender<Shown>) {
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("runtime of the launcher")
            .block_on(session::run(launcher, pressed, |now| {
                let _ = shown.send(now);
            }));
    });
}

pub fn open(launcher: Result<Launcher, String>) {
    let (press, pressed) = unbounded_channel();
    let (show, mut shown) = unbounded_channel();
    match launcher {
        Ok(launcher) => work(launcher, pressed, show),
        Err(e) => drop(show.send(Shown::Failed(e))),
    }
    Application::new().run(move |cx: &mut App| {
        if let Err(e) = cx
            .text_system()
            .add_fonts(FONTS.map(Cow::Borrowed).to_vec())
        {
            eprintln!("embedded fonts not loaded: {e}");
        }
        let view = cx.new(|_| LauncherWindow {
            shown: Shown::Step(Step::Looking),
            press,
        });
        let weak = view.downgrade();
        cx.spawn(async move |cx| {
            while let Some(mut now) = shown.recv().await {
                // Only the last: a download tells more than can be drawn.
                while let Ok(next) = shown.try_recv() {
                    now = next;
                }
                let done = now == Shown::Done;
                let drawn = weak.update(cx, |window, cx| {
                    window.shown = now;
                    cx.notify();
                    if done {
                        cx.quit();
                    }
                });
                if drawn.is_err() {
                    break;
                }
            }
        })
        .detach();
        // Without its window there is nothing left to do.
        cx.on_window_closed(|cx| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(520.0), px(300.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                is_resizable: false,
                titlebar: Some(TitlebarOptions {
                    title: Some("Hakurei".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, _| view,
        )
        .expect("open the launcher's window");
        cx.activate(true);
    });
}
