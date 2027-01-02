//! The window in which the player reports somebody.

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, rgb,
};
use hakurei_client::world::{ReportPlayerRequest, ReportReason};
use tokio::sync::mpsc;

use crate::friends::field;
use crate::social_link::SocialCommand;
use crate::text_input::TextInput;
use crate::theme;

const REASONS: &[(ReportReason, &str)] = &[
    (ReportReason::Harassment, "Insults or threats"),
    (ReportReason::Spam, "Spam"),
    (ReportReason::Cheating, "Cheating"),
    (ReportReason::Name, "Offensive name"),
    (ReportReason::Other, "Something else"),
];

/// The longest note the server takes.
const LONGEST_NOTE: usize = 200;

pub struct ReportWindow {
    number: u64,
    name: String,
    /// The last messages from them.
    heard: Vec<String>,
    reason: Option<ReportReason>,
    note: Entity<TextInput>,
    commands: mpsc::UnboundedSender<SocialCommand>,
    /// Closes the window.
    done: mpsc::UnboundedSender<()>,
}

impl ReportWindow {
    pub fn new(
        commands: mpsc::UnboundedSender<SocialCommand>,
        done: mpsc::UnboundedSender<()>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            number: 0,
            name: String::new(),
            heard: Vec::new(),
            reason: None,
            note: cx.new(|cx| TextInput::new("What happened? (optional)", LONGEST_NOTE, cx)),
            commands,
            done,
        }
    }

    /// Begin a report about a player.
    pub fn about(&mut self, number: u64, name: String, heard: Vec<String>, cx: &mut Context<Self>) {
        (self.number, self.name, self.heard) = (number, name, heard);
        self.reason = None;
        self.note.update(cx, |note, cx| note.set_text("", cx));
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let Some(reason) = self.reason else {
            return;
        };
        let report = ReportPlayerRequest {
            number: self.number,
            reason: reason.into(),
            note: self.note.read(cx).text().trim().to_string(),
            heard: self.heard.clone(),
        };
        let name = self.name.clone();
        let _ = self.commands.send(SocialCommand::Report(name, report));
        let _ = self.done.send(());
    }
}

impl Render for ReportWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = |text: String| div().text_sm().text_color(rgb(theme::soft())).child(text);
        let reasons = REASONS.iter().enumerate().map(|(i, (reason, label))| {
            let chosen = self.reason == Some(*reason);
            theme::choice(("reason", i), *label, chosen).on_click(cx.listener(
                move |window, _, _, cx| {
                    window.reason = Some(*reason);
                    cx.notify();
                },
            ))
        });
        let reasons: Vec<_> = reasons.collect();
        let sends = match self.heard.len() {
            0 => "You have no messages from them that could go along.".to_string(),
            1 => "Their last message to you goes along:".to_string(),
            n => format!("Their last {n} messages to you go along:"),
        };
        let heard = self.heard.iter().map(|text| muted(format!("“{text}”")));
        let send = match self.reason {
            Some(_) => theme::primary("send-report", "Send the report")
                .on_click(cx.listener(|window, _, _, cx| window.send(cx))),
            None => theme::primary_disabled("send-report", "Send the report"),
        };
        div()
            .w(theme::wide(520.0))
            .flex()
            .flex_col()
            .gap_4()
            .child(theme::title(format!("What is wrong with {}?", self.name)).text_lg())
            .child(div().flex().flex_wrap().gap_2().children(reasons))
            .child(field(&self.note))
            .child(
                div()
                    .id("heard")
                    .max_h(theme::u(180.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(muted(sends))
                    .children(heard),
            )
            .child(muted(
                "Only those who run the game read this. If you do not want to hear from them, \
                 block them as well."
                    .into(),
            ))
            .child(div().flex().child(send))
    }
}
