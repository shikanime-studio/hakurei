//! The panel about the incident that everybody ends together.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px, relative, rgb};
use hakurei_client::world::IncidentView;
use hakurei_content::{Incident, find_incident};

use crate::theme;

/// The incident of this week, if this program knows it.
pub fn current(view: &IncidentView) -> Option<&'static Incident> {
    find_incident(&view.incident)
}

pub fn is_over(view: &IncidentView) -> bool {
    view.won >= view.goal
}

/// Whether a seat at the feast waits for the player.
pub fn is_invited(view: &IncidentView) -> bool {
    current(view).is_some() && is_over(view) && view.helped > 0 && !view.feasted
}

/// What the player has done, or what they can do next.
fn advice(view: &IncidentView) -> String {
    match (is_over(view), view.helped) {
        (false, 0) => "Win a duel anywhere to help.".into(),
        (false, 1) => "You have won 1 of these duels.".into(),
        (false, helped) => format!("You have won {helped} of these duels."),
        (true, 0) => "Others ended it this time.".into(),
        (true, _) if view.feasted => "You were at the feast.".into(),
        (true, _) => {
            "There is a feast at the torii gate of the shrine, and you are invited.".into()
        }
    }
}

pub fn panel(view: &IncidentView) -> Option<AnyElement> {
    let incident = current(view)?;
    let over = is_over(view);
    let done = (view.won as f32 / view.goal.max(1) as f32).min(1.0);
    let progress = (!over).then(|| {
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgb(theme::LINE))
                    .child(
                        div()
                            .h_full()
                            .w(relative(done))
                            .rounded_full()
                            .bg(rgb(incident.sun)),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .child(format!("{} of {} duels", view.won, view.goal)),
            )
    });
    let about = if over { incident.over } else { incident.about };
    Some(
        theme::night()
            .border_l_4()
            .border_color(rgb(incident.sun))
            .px_3()
            .py_2()
            .flex()
            .flex_col()
            .gap_1()
            .child(theme::title(incident.name).text_color(rgb(theme::GOLD)))
            .child(div().text_sm().child(about))
            .children(progress)
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(theme::MUTED))
                    .child(advice(view)),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_helpers_are_invited_and_only_once() {
        let view = IncidentView {
            incident: "scarlet_mist".into(),
            won: 30,
            goal: 30,
            helped: 2,
            ..Default::default()
        };
        assert!(is_invited(&view));
        let early = IncidentView {
            won: 29,
            ..view.clone()
        };
        assert!(!is_invited(&early));
        assert_eq!(advice(&early), "You have won 2 of these duels.");
        let idle = IncidentView {
            helped: 0,
            ..view.clone()
        };
        assert!(!is_invited(&idle));
        let been = IncidentView {
            feasted: true,
            ..view
        };
        assert!(!is_invited(&been));
        assert!(!is_invited(&IncidentView::default()), "a quiet week");
    }
}
