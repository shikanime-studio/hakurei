//! Character select (#430).
//!
//! A click sends the chosen class id over `select_tx` and the shell advances
//! the state machine.

use gpui::{
    Context, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, WeakEntity,
    div, img, rgb,
};
use hakurei_core::world as core;
use hakurei_core::world::character::budget_for_class;
use tokio::sync::mpsc;

use crate::{art, danmaku, theme};

/// A character the player can play as.
pub struct Entry {
    pub class: u32,
    pub name: &'static str,
    kanji: &'static str,
    pub title: &'static str,
    style: &'static str,
    wheel: &'static str,
}

pub const ROSTER: &[Entry] = &[
    Entry {
        class: core::REIMU,
        name: "Reimu Hakurei",
        kanji: "博麗霊夢",
        title: "Shrine maiden of the border",
        style: "Amulets that seal one foe, a blast around her, and a push to keep danger away.",
        wheel: "wheel-reimu",
    },
    Entry {
        class: core::MARISA,
        name: "Marisa Kirisame",
        kanji: "霧雨魔理沙",
        title: "Ordinary magician of the forest",
        style: "Long range and raw power. One Master Spark spends most of a turn.",
        wheel: "wheel-marisa",
    },
];

pub fn character_name(class: u32) -> &'static str {
    match class {
        core::REIMU => "Reimu",
        core::MARISA => "Marisa",
        core::CIRNO => "Cirno",
        core::REMILIA => "Remilia",
        hakurei_content::MOMIJI => "Momiji",
        hakurei_content::NITORI => "Nitori",
        hakurei_content::YUUGI => "Yuugi",
        hakurei_content::PARSEE => "Parsee",
        hakurei_content::KOMACHI => "Komachi",
        _ => hakurei_content::catalog()
            .character(class)
            .map_or("Unknown", |character| character.name),
    }
}

pub struct CharSelect {
    select_tx: mpsc::UnboundedSender<u32>,
    pub(crate) this: Option<WeakEntity<CharSelect>>,
}

impl CharSelect {
    pub fn new(select_tx: mpsc::UnboundedSender<u32>) -> Self {
        Self {
            select_tx,
            this: None,
        }
    }

    fn portrait(&self, entry: &'static Entry) -> impl IntoElement + use<> {
        let select_tx = self.select_tx.clone();
        let class = entry.class;
        let (ap, mp) = budget_for_class(class);
        let budget = |value: u32, label: &'static str| {
            div()
                .flex()
                .items_baseline()
                .gap_1()
                .child(theme::title(value.to_string()).text_xl())
                .child(div().text_sm().text_color(rgb(theme::soft())).child(label))
        };
        let label = format!(
            "{}. {}. {} {ap} action points, {mp} steps.",
            entry.name, entry.title, entry.style
        );
        theme::control(class as usize, gpui::Role::Button, label)
            .w(theme::wide(390.0))
            .on_click(move |_, _, _| {
                let _ = select_tx.send(class);
            })
            .child(
                theme::panel_of(danmaku::style(class).color)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .relative()
                            .mt_1()
                            .h(theme::u(300.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(theme::mist()))
                            .child(danmaku::wheel(
                                entry.wheel,
                                danmaku::style(class),
                                theme::scaled(138.0),
                            ))
                            .children(
                                art::class_figure(class, 290.0)
                                    .map(|f| img(f).w(theme::u(210.0)).h(theme::u(280.0))),
                            ),
                    )
                    .child(
                        div()
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_baseline()
                                    .justify_between()
                                    .child(theme::title(entry.name).text_2xl())
                                    .child(
                                        theme::title(entry.kanji).text_color(rgb(theme::accent())),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme::soft()))
                                    .child(entry.title),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(theme::u(21.0))
                                    .child(entry.style),
                            )
                            .child(
                                div()
                                    .pt_1()
                                    .flex()
                                    .gap_5()
                                    .child(budget(ap, "action points"))
                                    .child(budget(mp, "steps")),
                            ),
                    ),
            )
    }
}

impl Render for CharSelect {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .text_color(rgb(theme::ink()))
            .children(art::backdrop_layer("hakurei_shrine"))
            .child(theme::shade(0.0, 0xd8, 0x70))
            .child(theme::scrolled(
                "who",
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_5()
                    .child(theme::title("Who will settle this incident?").text_3xl())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap_6()
                            .children(ROSTER.iter().map(|e| self.portrait(e))),
                    ),
            ))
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

    #[test]
    fn everyone_on_the_roster_has_a_figure() {
        for entry in ROSTER {
            assert!(art::class_figure(entry.class, 300.0).is_some());
        }
    }
}
