//! Prelude: the title and the intro story, shown once per launch before
//! character select. Original writing in Touhou's spirit; no verbatim ZUN text.

use gpui::{
    Context, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, WeakEntity,
    div, px, relative, rgb,
};
use tokio::sync::mpsc;

use crate::{art, danmaku, theme};

const PRELUDE: &[&str] = &[
    "Gensokyo, the sealed land beyond the border of worlds.",
    "Youkai and gods walk its roads; humans pray at its shrines. Lately the \
     barrier has thinned, and incidents ripple outward from the Hakurei Shrine.",
    "You arrive with a deck of spell cards and a question: what is stirring in \
     the forest, the lake, and the mansion beyond it?",
];

pub struct Prelude {
    done_tx: mpsc::UnboundedSender<()>,
    pub(crate) this: Option<WeakEntity<Prelude>>,
}

impl Prelude {
    pub fn new(done_tx: mpsc::UnboundedSender<()>) -> Self {
        Self {
            done_tx,
            this: None,
        }
    }
}

impl Render for Prelude {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let done_tx = self.done_tx.clone();
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .text_color(rgb(theme::TEXT))
            .children(art::backdrop_layer("title"))
            .child(theme::shade(270.0, 0xe0, 0x00).w(relative(0.56)))
            // Clear of the text on the left.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(relative(0.52))
                    .child(danmaku::petals("title-petals")),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(88.0))
                    .h_full()
                    .w(px(440.0))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap_4()
                            .child(
                                theme::title("Hakurei")
                                    .text_size(px(76.0))
                                    .line_height(px(84.0)),
                            )
                            .child(
                                theme::title("博麗")
                                    .text_size(px(26.0))
                                    .pb_3()
                                    .text_color(rgb(theme::GOLD)),
                            ),
                    )
                    .child(
                        div()
                            .mt_4()
                            .w(px(64.0))
                            .h(px(4.0))
                            .bg(rgb(theme::VERMILION)),
                    )
                    .child(
                        div()
                            .mt_6()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .line_height(px(26.0))
                            .children(PRELUDE.iter().map(|p| div().child(*p))),
                    )
                    .child(div().mt_8().flex().child(
                        theme::primary("prelude-begin", "Begin").text_xl().on_click(
                            move |_, _, _| {
                                let _ = done_tx.send(());
                            },
                        ),
                    )),
            )
            .child(theme::fan_work_note().absolute().bottom_4().left(px(88.0)))
    }
}
