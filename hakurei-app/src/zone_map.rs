//! Zone map: the world hub. Lists Gensokyo zones (hakurei-content), marks the
//! current location, and offers Travel buttons to linked zones. Battle seeding
//! follows the zone's encounter server-side.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};
use tokio::sync::mpsc;

pub struct ZoneMap {
    /// Current zone id (from the overworld task).
    pub current: Option<String>,
    travel_tx: mpsc::UnboundedSender<String>,
    pub(crate) this: Option<WeakEntity<ZoneMap>>,
}

impl ZoneMap {
    pub fn new(travel_tx: mpsc::UnboundedSender<String>) -> Self {
        Self {
            current: None,
            travel_tx,
            this: None,
        }
    }
}

impl Render for ZoneMap {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let current = self
            .current
            .clone()
            .unwrap_or_else(|| "hakurei_shrine".into());
        let this = self.this.clone();
        let zones: Vec<gpui::AnyElement> =
            hakurei_content::scenarios::ZONES
                .iter()
                .map(|z| {
                    let this = this.clone();
                    let travel_tx = self.travel_tx.clone();
                    let is_here = current == z.id;
                    let here = hakurei_content::find_zone(&current);
                    let linked = here.map(|h| h.links.contains(&z.id)).unwrap_or(false);
                    let travelable = linked && !is_here;
                    gpui::div()
                        .id(z.id)
                        .m_1()
                        .w(gpui::px(200.0))
                        .p_3()
                        .border_1()
                        .rounded_md()
                        .border_color(if is_here {
                            gpui::rgb(0xffd479)
                        } else if travelable {
                            gpui::rgb(0x66ccff)
                        } else {
                            gpui::rgb(0x555555)
                        })
                        .bg(if is_here {
                            gpui::rgb(0x2a2a30)
                        } else {
                            gpui::rgb(0x1d2026)
                        })
                        .opacity(if travelable || is_here { 1.0 } else { 0.55 })
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(gpui::div().text_sm().text_color(gpui::rgb(0xf0f0f0)).child(
                            format!("{}{}", z.name, if is_here { "  (here)" } else { "" }),
                        ))
                        .child(gpui::div().text_xs().text_color(gpui::rgb(0x8a8f98)).child(
                            match z.encounter {
                                Some(s) => format!("encounter: {s}"),
                                None => format!("{:?} · no encounter", z.role),
                            },
                        ))
                        .child(if travelable {
                            gpui::div()
                                .text_xs()
                                .text_color(gpui::rgb(0x66ccff))
                                .child("Travel →")
                                .into_any_element()
                        } else {
                            gpui::div().into_any_element()
                        })
                        .on_click(move |_, _, cx| {
                            if travelable {
                                let _ = travel_tx.send(z.id.to_string());
                                if let Some(this) = this.clone() {
                                    let _ = this.update(cx, |_, cx| cx.notify());
                                }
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
            .gap_3()
            .bg(gpui::rgb(0x191b1f))
            .text_color(gpui::rgb(0xf0f0f0))
            .child(
                gpui::div()
                    .text_xl()
                    .child("Gensokyo — travel to a linked zone, then declare your deck"),
            )
            .child(
                gpui::div()
                    .text_sm()
                    .text_color(gpui::rgb(0x8a8f98))
                    .child(format!("You are at: {current}")),
            )
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_center()
                    .children(zones),
            )
    }
}
