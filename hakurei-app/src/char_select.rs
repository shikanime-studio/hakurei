//! gpui character select screen (#430 — port of the old Bevy roster).
//!
//! Renders the roster as buttons; a click sends the chosen class id over
//! `select_tx` and the shell advances the state machine. The deck picker that
//! used to live in this file moves to the deck screen port (#431).

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};
use hakurei_core::world as core;
use tokio::sync::mpsc;

const ROSTER: &[(u32, &str)] = &[(core::REIMU, "Reimu"), (core::MARISA, "Marisa")];

pub fn character_name(class: u32) -> &'static str {
    match class {
        core::REIMU => "Reimu",
        core::MARISA => "Marisa",
        core::CIRNO => "Cirno",
        core::REMILIA => "Remilia",
        hakurei_content::MEILING => "Meiling",
        hakurei_content::YOUMU => "Youmu",
        hakurei_content::YUYUKO => "Yuyuko",
        _ => "Unknown",
    }
}

pub struct CharSelect {
    select_tx: mpsc::UnboundedSender<u32>,
    selected: Option<u32>,
    pub(crate) this: Option<WeakEntity<CharSelect>>,
}

impl CharSelect {
    pub fn new(select_tx: mpsc::UnboundedSender<u32>) -> Self {
        Self {
            select_tx,
            selected: None,
            this: None,
        }
    }
}

impl Render for CharSelect {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let this = self.this.clone();
        let buttons: Vec<gpui::AnyElement> = ROSTER
            .iter()
            .map(|(class, name)| {
                let this = this.clone();
                let selected = self.selected == Some(*class);
                gpui::div()
                    .id(*class as usize)
                    .m_2()
                    .px_6()
                    .py_3()
                    .border_1()
                    .border_color(if selected {
                        gpui::rgb(0x66ccff)
                    } else {
                        gpui::rgb(0x888888)
                    })
                    .cursor_pointer()
                    .child(format!("{name}{}", if selected { " ✓" } else { "" }))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = this.clone() {
                            let _ = this.update(cx, move |view, cx| {
                                view.selected = Some(*class);
                                let _ = view.select_tx.send(*class);
                                cx.notify();
                            });
                        }
                    })
                    .into_any_element()
            })
            .collect();
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(gpui::rgb(0x191b1f))
            .text_color(gpui::rgb(0xf0f0f0))
            .child(gpui::div().text_2xl().child("Choose your character"))
            .child(
                gpui::div()
                    .text_sm()
                    .text_color(gpui::rgb(0x8a8f98))
                    .child("Your pick decides which spellcards you can declare next."),
            )
            .child(gpui::div().flex().flex_row().children(buttons))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::{MARISA, REIMU};

    #[test]
    fn roster_names_resolve() {
        assert_eq!(character_name(REIMU), "Reimu");
        assert_eq!(character_name(MARISA), "Marisa");
        assert_eq!(character_name(999), "Unknown");
    }
}
