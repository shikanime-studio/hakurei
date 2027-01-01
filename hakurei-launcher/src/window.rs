//! The window of the launcher: a line that says what happens, how far it is, and
//! at most one button.

use std::borrow::Cow;

use gpui::{
    App, AppContext, Bounds, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, TitlebarOptions, Window, WindowAppearance,
    WindowBounds, WindowOptions, div, prelude::FluentBuilder, px, relative, rgb, size, text,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::session::{self, Shown};
use crate::update::{Launcher, Step};

// The colours of the game by day and in the evening: hakurei-app/src/theme.rs,
// which also checks their contrast.
struct Colors {
    sheet: u32,
    mist: u32,
    edge: u32,
    ink: u32,
    soft: u32,
    accent: u32,
}

const LIGHT: Colors = Colors {
    sheet: 0xffffff,
    mist: 0xe4eef5,
    edge: 0x6b7d90,
    ink: 0x1c2a3c,
    soft: 0x4b5a6c,
    accent: 0xa3202b,
};
const DARK: Colors = Colors {
    sheet: 0x22324a,
    mist: 0x1a2738,
    edge: 0x8ca0ba,
    ink: 0xeef4fa,
    soft: 0xb4c3d3,
    accent: 0xff9d95,
};
const RED: u32 = 0xa3202b;

const FONTS: [&[u8]; 3] = [
    include_bytes!("../../hakurei-app/assets/content/fonts/KaiseiTokumin-ExtraBold.ttf"),
    include_bytes!("../../hakurei-app/assets/content/fonts/Inter-Regular.ttf"),
    include_bytes!("../../hakurei-app/assets/content/fonts/Inter-Bold.ttf"),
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
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (says, button) = words(&self.shown);
        let done = match self.shown {
            Shown::Step(Step::Downloading { done, size }) => Some(done as f32 / size.max(1) as f32),
            _ => None,
        };
        let colors = match window.appearance() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => &DARK,
            _ => &LIGHT,
        };
        let press = self.press.clone();
        div()
            .size_full()
            .bg(rgb(colors.sheet))
            .text_color(rgb(colors.ink))
            .font_family("Inter")
            .border_t_4()
            .border_color(rgb(colors.accent))
            .p_8()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .font_family("Kaisei Tokumin")
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_3xl()
                    .child(text!("Hakurei")),
            )
            .child(div().child(text!(says)))
            .children(done.map(|done| {
                div()
                    .id("done")
                    .role(Role::ProgressIndicator)
                    .aria_label("Downloaded")
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(100.0)
                    .aria_numeric_value(f64::from((done * 100.0).round()))
                    .h(px(8.0))
                    .w_full()
                    .border_1()
                    .border_color(rgb(colors.edge))
                    .bg(rgb(colors.mist))
                    .child(div().h_full().w(relative(done)).bg(rgb(colors.accent)))
            }))
            .children(button.map(|label| {
                div().flex().child(
                    div()
                        .id("button")
                        .role(Role::Button)
                        .aria_label(label)
                        .tab_index(0)
                        .px_8()
                        .py_2()
                        .border(px(3.0))
                        .map(|button| match self.shown {
                            Shown::SigningIn => {
                                button.bg(rgb(colors.mist)).border_color(rgb(colors.mist))
                            }
                            _ => button
                                .bg(rgb(RED))
                                .border_color(rgb(RED))
                                .text_color(rgb(0xffffff)),
                        })
                        .focus_visible(|s| s.border_color(rgb(colors.ink)))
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
                    .text_color(rgb(colors.soft))
                    .child(text!(
                        "Unofficial fan work based on Touhou Project by ZUN / Team Shanghai Alice"
                    )),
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
    gpui_platform::application().run(move |cx: &mut App| {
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
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(520.0), px(300.0)), cx);
        let opened = cx.open_window(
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
        );
        cx.spawn(async move |_| {
            if let Err(e) = opened.await {
                eprintln!("no window: {e}");
                std::process::exit(1);
            }
        })
        .detach();
        cx.activate(true);
    });
}
