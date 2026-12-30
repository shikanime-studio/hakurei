//! The window about the two sides that compete for faith, and who leads where.

use gpui::{
    AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, relative, rgb,
};
use hakurei_client::world::{Contest, Contests};
use hakurei_content::{SIDES, Side, find_side, find_zone};
use tokio::sync::mpsc;

use crate::social_link::{SocialCommand, SocialUpdate};
use crate::theme;

pub struct ContestWindow {
    /// Not known until the server has told it.
    contests: Option<Contests>,
    /// Of the buttons, one for each side.
    buttons: [FocusHandle; SIDES.len()],
    commands: mpsc::UnboundedSender<SocialCommand>,
}

/// The time until the next week begins, for a sentence.
fn time_left(seconds: u64) -> String {
    let (days, hours) = (seconds / 86_400, seconds / 3600);
    match (days, hours) {
        (0, 0) => "less than an hour".into(),
        (0, 1) => "1 hour".into(),
        (0, hours) => format!("{hours} hours"),
        (1, _) => "1 day".into(),
        (days, _) => format!("{days} days"),
    }
}

/// What somebody reads about the region of a contest that nobody, or somebody,
/// leads in this week.
fn who_leads(leader: Option<&Side>) -> String {
    match leader {
        Some(side) => format!(
            "{} lead this week and hold a festival with a market.",
            side.name
        ),
        None => "Nobody leads this week.".into(),
    }
}

/// Whether the button of a side does something: leaving always works, and
/// choosing once a week.
fn can_press(side: &Side, contests: &Contests) -> bool {
    contests.side == side.id || !contests.chosen
}

/// The regions with a leader, each with who leads it.
pub fn leaders(contests: &Contests) -> impl Iterator<Item = (&'static str, &'static Side)> {
    contests
        .contests
        .iter()
        .filter_map(|contest| Some((find_zone(&contest.zone)?.id, find_side(&contest.leader)?)))
}

fn muted(text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div().text_sm().text_color(rgb(theme::MUTED)).child(text)
}

/// The sign of a side on its colour.
fn banner(side: &Side) -> AnyElement {
    div()
        .w(px(44.0))
        .h(px(60.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .border_t_2()
        .border_color(rgb(theme::GOLD))
        .bg(rgb(side.color))
        .child(theme::title(side.sign).text_2xl())
        .into_any_element()
}

/// One region: how much of the week's faith each side has there.
fn region(contest: &Contest) -> Option<AnyElement> {
    let zone = find_zone(&contest.zone)?;
    let known = contest.standings.iter();
    let known: Vec<_> = known
        .filter_map(|standing| Some((find_side(&standing.side)?, standing.faith)))
        .collect();
    let all: u64 = known.iter().map(|(_, faith)| faith).sum();
    let parts = known.iter().filter(|_| all > 0).map(|(side, faith)| {
        div()
            .h_full()
            .w(relative(*faith as f32 / all as f32))
            .bg(rgb(side.color))
    });
    let numbers = known
        .iter()
        .map(|(side, faith)| div().child(format!("{}: {faith}", side.name)));
    let bar = div()
        .w_full()
        .h(px(12.0))
        .rounded_sm()
        .overflow_hidden()
        .flex()
        .bg(rgb(theme::LINE))
        .children(parts);
    Some(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(theme::title(zone.name))
            .child(muted(who_leads(find_side(&contest.leader))))
            .child(bar)
            .child(div().flex().justify_between().text_sm().children(numbers))
            .into_any_element(),
    )
}

impl ContestWindow {
    pub fn new(commands: mpsc::UnboundedSender<SocialCommand>, cx: &mut Context<Self>) -> Self {
        Self {
            contests: None,
            buttons: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            commands,
        }
    }

    pub fn apply(&mut self, update: &SocialUpdate) {
        if let SocialUpdate::Contests(contests) = update {
            self.contests = Some(contests.clone());
        }
    }

    /// Whether Enter and Space belong to a button of this window.
    pub fn is_focused(&self, window: &Window) -> bool {
        self.buttons.iter().any(|button| button.is_focused(window))
    }

    /// Whether the focus is on a button that can be pressed.
    pub fn is_ready(&self, window: &Window) -> bool {
        let mut sides = SIDES.iter().zip(&self.buttons);
        let focused = sides.find(|(_, button)| button.is_focused(window));
        let contests = self.contests.as_ref();
        focused
            .zip(contests)
            .is_some_and(|((side, _), contests)| can_press(side, contests))
    }

    fn side(&self, side: &'static Side, contests: &Contests, cx: &mut Context<Self>) -> AnyElement {
        let own = contests.side == side.id;
        let button = &self.buttons[SIDES.iter().position(|s| s == side).unwrap_or_default()];
        let send = |id: &'static str, label: &'static str, to: &'static str| {
            let click = cx.listener(move |window, _, _, _| {
                let _ = window.commands.send(SocialCommand::Support(to.into()));
            });
            match to {
                "" => theme::secondary(id, label),
                _ => theme::primary(id, label),
            }
            .border_2()
            .track_focus(button)
            .focus(|s| s.border_color(rgb(theme::TEXT)))
            .on_click(click)
        };
        let action = match (own, contests.chosen) {
            (true, _) => send("leave-side", "Leave this side", ""),
            (false, true) => theme::primary_disabled(side.id, "Choose again on Monday"),
            (false, false) => send(side.id, "Support", side.id),
        };
        let home = find_zone(side.home).map_or("", |zone| zone.name);
        div()
            .flex_1()
            .min_w_0()
            .p_3()
            .rounded_sm()
            .border_1()
            .border_color(rgb(if own { theme::GOLD } else { theme::LINE }))
            .flex()
            .flex_col()
            .justify_between()
            .gap_3()
            .child(
                div().flex().gap_3().child(banner(side)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(theme::title(side.name).text_lg())
                        .child(muted(format!("At home in: {home}")))
                        .child(div().text_sm().child(side.about)),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(action)
                    .children(own.then(|| {
                        div()
                            .text_sm()
                            .text_color(rgb(theme::GOLD))
                            .child("Your side")
                    })),
            )
            .into_any_element()
    }
}

impl Render for ContestWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().w(px(680.0)).flex().flex_col().gap_4();
        let Some(contests) = self.contests.clone() else {
            return page.child(muted("The shrine is still counting."));
        };
        let sides = SIDES.iter().map(|side| self.side(side, &contests, cx));
        let sides: Vec<_> = sides.collect();
        let left = time_left(contests.seconds_left);
        page.child(muted(
            "Win a duel in one of these regions, and your side earns faith there. Whoever has \
             more at the end of the week leads the region in the next one. The side behind \
             earns more for each win.",
        ))
        .child(div().flex().gap_4().children(sides))
        .children(contests.contests.iter().filter_map(region))
        .child(
            div()
                .flex()
                .justify_between()
                .child(muted(format!("The week ends in {left}.")))
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme::GOLD))
                        .child(format!("You have earned {} this week", contests.earned)),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_week_ends_in_words() {
        let words = [0, 3600, 7200, 86_400, 300_000].map(time_left);
        let hour = "less than an hour";
        assert_eq!(words, [hour, "1 hour", "2 hours", "1 day", "3 days"]);
    }

    #[test]
    fn a_chosen_side_can_only_be_left() {
        let [magicians, mountain] = SIDES else {
            panic!("there are two sides");
        };
        let press = |side: &str, chosen| {
            let contests = Contests {
                side: side.into(),
                chosen,
                ..Default::default()
            };
            [magicians, mountain].map(|side| can_press(side, &contests))
        };
        assert_eq!(press("", false), [true, true]);
        assert_eq!(press("mountain", true), [false, true]);
        assert_eq!(press("mountain", false), [true, true], "a new week");
        assert_eq!(press("", true), [false, false]);
    }

    #[test]
    fn only_known_regions_and_sides_lead() {
        let contest = |zone: &str, leader: &str| Contest {
            zone: zone.into(),
            standings: Vec::new(),
            leader: leader.into(),
        };
        let contests = Contests {
            contests: vec![
                contest("forest_of_magic", "mountain"),
                contest("youkai_mountain", ""),
                contest("from_a_newer_server", "mountain"),
            ],
            ..Default::default()
        };
        let leaders: Vec<_> = leaders(&contests).map(|(z, side)| (z, side.id)).collect();
        assert_eq!(leaders, [("forest_of_magic", "mountain")]);
    }
}
