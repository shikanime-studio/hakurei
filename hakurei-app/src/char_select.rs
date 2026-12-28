//! Character select (#430).
//!
//! A click sends the chosen class id over `select_tx` and the shell advances
//! the state machine.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity, div, img, px, rgb, rgba,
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
        hakurei_content::MEILING => "Meiling",
        hakurei_content::YOUMU => "Youmu",
        hakurei_content::YUYUKO => "Yuyuko",
        hakurei_content::MOKOU => "Mokou",
        hakurei_content::REISEN => "Reisen",
        hakurei_content::TEWI => "Tewi",
        hakurei_content::KAGUYA => "Kaguya",
        hakurei_content::EIRIN => "Eirin",
        hakurei_content::MOMIJI => "Momiji",
        hakurei_content::NITORI => "Nitori",
        hakurei_content::YUUGI => "Yuugi",
        hakurei_content::PARSEE => "Parsee",
        hakurei_content::KOMACHI => "Komachi",
        _ => "Unknown",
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
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme::SUMI_SOFT))
                        .child(label),
                )
        };
        div()
            .id(class as usize)
            .w(px(400.0))
            .flex()
            .flex_col()
            .rounded_sm()
            .border_2()
            .border_color(rgba(0xffffff30))
            .bg(rgba(theme::NIGHT << 8 | 0xf0))
            .hover(|s| s.border_color(rgb(theme::GOLD)))
            .cursor_pointer()
            .on_click(move |_, _, _| {
                let _ = select_tx.send(class);
            })
            .child(
                div()
                    .relative()
                    .h(px(330.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(danmaku::wheel(entry.wheel, danmaku::style(class), 150.0))
                    .children(
                        art::class_figure(class, 300.0).map(|f| img(f).w(px(225.0)).h(px(300.0))),
                    ),
            )
            .child(
                theme::paper()
                    .border_color(rgb(danmaku::style(class).color))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .child(theme::title(entry.name).text_2xl())
                            .child(theme::title(entry.kanji).text_color(rgb(theme::VERMILION))),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme::SUMI_SOFT))
                            .child(entry.title),
                    )
                    .child(div().text_sm().line_height(px(21.0)).child(entry.style))
                    .child(
                        div()
                            .pt_1()
                            .flex()
                            .gap_5()
                            .child(budget(ap, "action points"))
                            .child(budget(mp, "steps")),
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
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_5()
            .text_color(rgb(theme::TEXT))
            .children(art::backdrop_layer("hakurei_shrine"))
            .child(theme::shade(0.0, 0xc0, 0x60))
            .child(theme::title("Who will settle this incident?").text_3xl())
            .child(
                div()
                    .flex()
                    .gap_8()
                    .children(ROSTER.iter().map(|e| self.portrait(e))),
            )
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
