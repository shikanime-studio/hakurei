//! Prelude: the title and the intro story, shown once per launch before
//! character select. Original writing in Touhou's spirit; no verbatim ZUN text.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, div, relative, rgb,
};
use tokio::sync::mpsc;

use crate::{art, theme};

const PRELUDE: &[&str] = &[
    "Gensokyo, the sealed land beyond the border of worlds.",
    "Quarrels here are settled by spell card: you call out its name, and only \
     then may you cast it. This week, the names have started to go missing.",
    "You have come to the Hakurei Shrine to keep its records. You brought a \
     brush, an empty ledger, and very sensible shoes.",
];

pub struct Prelude {
    done_tx: mpsc::UnboundedSender<()>,
}

impl Prelude {
    pub fn new(done_tx: mpsc::UnboundedSender<()>) -> Self {
        Self { done_tx }
    }
}

/// The first screens: a place behind paper, and the same place clear in a round
/// window. What there is to read stands on the left.
pub fn opening(content: gpui::AnyElement) -> gpui::Div {
    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .text_color(rgb(theme::ink()))
        .children(art::backdrop_layer("title"))
        .child(theme::round_window((0.72, 0.47), 0.40))
        // Large text needs the place of the window.
        .children(theme::is_large().then(|| theme::shade(0.0, 0xdc, 0xdc)))
        .child(theme::shade(270.0, 0xff, 0x00).w(relative(0.6)))
        .child(
            div()
                .absolute()
                .top(relative(0.13))
                .right(relative(0.035))
                .child(theme::upright_sign(theme::kanji("hakurei_shrine"))),
        )
        .child(
            div()
                .id("opening")
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .max_w(relative(0.94))
                .pl(relative(0.065))
                .overflow_y_scroll()
                .track_scroll(&theme::page_scroll())
                .flex()
                .flex_col()
                .child(
                    div()
                        .my_auto()
                        .flex_none()
                        .pt_8()
                        .w(theme::u(440.0))
                        .max_w_full()
                        .child(content),
                )
                .child(theme::fan_work_note().flex_none().pt_4().pb_4()),
        )
}

impl Render for Prelude {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let done_tx = self.done_tx.clone();
        let begin = theme::primary("prelude-begin", "Begin")
            .text_xl()
            .on_click(move |_, _, _| {
                let _ = done_tx.send(());
            });
        let content = div()
            .flex()
            .flex_col()
            .child(
                theme::title("Hakurei")
                    .text_size(theme::u(80.0))
                    .line_height(theme::u(88.0)),
            )
            .child(
                div()
                    .mt_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .line_height(theme::u(26.0))
                    .children(PRELUDE.iter().map(|p| div().child(theme::words(*p)))),
            )
            .child(div().mt_6().flex().child(begin));
        opening(content.into_any_element())
    }
}
