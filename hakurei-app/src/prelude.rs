//! Prelude: the intro story shown once per launch before character select.
//! Original writing in Touhou's spirit — no verbatim ZUN text (licensing).

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};
use tokio::sync::mpsc;

const PRELUDE: &[&str] = &[
    "Gensokyo — the sealed land beyond the border of worlds.",
    "",
    "Youkai and gods walk its roads; humans pray at its shrines. Lately the",
    "barrier has thinned, and incidents ripple outward from the Hakurei Shrine.",
    "",
    "You arrive at the shrine with a deck of spellcards and a question:",
    "what is stirring in the forest, the lake, and the mansion beyond it?",
    "",
    "Travel the zones. Declare your deck. Cast your spellcards.",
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
        let lines: Vec<gpui::AnyElement> = PRELUDE
            .iter()
            .map(|l| {
                gpui::div()
                    .text_base()
                    .text_color(if l.is_empty() {
                        gpui::rgb(0x191b1f)
                    } else {
                        gpui::rgb(0xe8e0d0)
                    })
                    .child(l.to_string())
                    .into_any_element()
            })
            .collect();
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(gpui::rgb(0x14121a))
            .text_color(gpui::rgb(0xe8e0d0))
            .child(gpui::div().text_3xl().child("Hakurei"))
            .child(
                gpui::div()
                    .w(gpui::px(560.0))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(lines),
            )
            .child(
                gpui::div()
                    .id("prelude-begin")
                    .mt_4()
                    .px_6()
                    .py_3()
                    .border_1()
                    .border_color(gpui::rgb(0xcc4444))
                    .rounded_md()
                    .cursor_pointer()
                    .text_lg()
                    .child("Begin")
                    .on_click(move |_, _, _cx| {
                        let _ = done_tx.send(());
                    }),
            )
    }
}
