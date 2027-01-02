//! The window about ranked duels: how good the player is, who is best, and the
//! way to an opponent.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, rgb,
};
use hakurei_client::world::{RankedPlayer, Ranking};
use hakurei_content::{RANKED_LEVEL, RANKED_PAIR_A_DAY, rank_of};
use tokio::sync::mpsc;

use crate::social_link::SocialUpdate;
use crate::theme;

pub struct RankingWindow {
    /// Not known until the server has told it.
    ranking: Option<Ranking>,
    /// The player's record when they last looked for a duel.
    before: Option<RankedPlayer>,
    /// A duel is over, and the next ranking tells what it changed.
    finished: bool,
    looking: mpsc::UnboundedSender<()>,
}

fn duels(player: &RankedPlayer) -> u64 {
    player.won + player.lost + player.drawn
}

/// What a duel has changed, for the chat.
fn result(before: Option<&RankedPlayer>, now: &RankedPlayer) -> String {
    let rating = now.rating;
    let Some(before) = before else {
        return format!("Your rating is {rating}.");
    };
    if duels(before) == duels(now) {
        return format!(
            "Your rating stays at {rating}: only {RANKED_PAIR_A_DAY} duels a day with the same \
             player count."
        );
    }
    let change = rating - before.rating;
    let (old, new) = (rank_of(before.rating), rank_of(rating));
    let mut text = format!("Your rating is {rating} now ({change:+}).");
    if old != new {
        text += &format!(" You are called \u{201c}{}\u{201d}.", new.name);
    }
    text
}

fn record(player: &RankedPlayer) -> String {
    let mut text = format!("{} won, {} lost", player.won, player.lost);
    if player.drawn > 0 {
        text += &format!(", {} drawn", player.drawn);
    }
    text
}

fn muted(text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .text_sm()
        .text_color(rgb(theme::soft()))
        .child(theme::words(text))
}

/// One line of the best players.
fn line(player: &RankedPlayer, own: bool) -> AnyElement {
    let name = player.player.as_ref().map_or("", |p| p.name.as_str());
    let rank = rank_of(player.rating).name;
    div()
        .id(("place", player.place as usize))
        .role(Role::Label)
        .aria_value(format!(
            "{}, {name}, {rank}, {}, rating {}",
            player.place,
            record(player),
            player.rating
        ))
        .flex()
        .items_center()
        .gap_3()
        .px_2()
        .py_1()
        .border_b_1()
        .border_color(rgb(theme::line()))
        .text_sm()
        .text_color(rgb(if own { theme::accent() } else { theme::ink() }))
        .child(div().w(theme::u(28.0)).child(player.place.to_string()))
        .child(div().flex_1().min_w_0().truncate().child(name.to_string()))
        .child(
            div()
                .w(theme::u(150.0))
                .text_color(rgb(theme::soft()))
                .child(rank),
        )
        .child(div().w(theme::u(130.0)).child(record(player)))
        .child(div().w(theme::u(44.0)).child(player.rating.to_string()))
        .into_any_element()
}

impl RankingWindow {
    pub fn new(looking: mpsc::UnboundedSender<()>) -> Self {
        Self {
            ranking: None,
            before: None,
            finished: false,
            looking,
        }
    }

    /// The player looks for a duel now.
    pub fn begin(&mut self) {
        self.before = self.ranking.as_ref().and_then(|r| r.own.clone());
    }

    /// A ranked duel of the player is over.
    pub fn finish(&mut self) {
        self.finished = true;
    }

    /// What the player should read about it in the chat.
    pub fn apply(&mut self, update: &SocialUpdate) -> Vec<String> {
        let SocialUpdate::Ranking(ranking) = update else {
            return Vec::new();
        };
        let mut news = Vec::new();
        if std::mem::take(&mut self.finished)
            && let Some(own) = &ranking.own
        {
            news.push(result(self.before.take().as_ref(), own));
        }
        let waited = self.ranking.as_ref().is_some_and(|r| r.waiting);
        if ranking.waiting && !waited {
            news.push("Somebody looks for a ranked duel. Press R to meet them.".into());
        }
        self.ranking = Some(ranking.clone());
        news
    }
}

impl Render for RankingWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().w(theme::wide(620.0)).flex().flex_col().gap_4();
        let Some(ranking) = &self.ranking else {
            return page.child(muted("The tengu are still counting."));
        };
        let own = ranking.own.clone().unwrap_or_default();
        let number = own.player.as_ref().map(|player| player.number);
        let standing = match own.place {
            0 => "You have not played yet.".to_string(),
            place => format!("Place {place}, {}", record(&own)),
        };
        let look = cx.listener(|window, _, _, _| {
            let _ = window.looking.send(());
        });
        let button = theme::primary("find-opponent", "Find an opponent").on_click(look);
        let waiting = match ranking.waiting {
            true => "Somebody is waiting now.",
            false => "Nobody is waiting. You would be the first.",
        };
        let best = ranking.best.iter().map(|player| {
            let same = player.player.as_ref().map(|player| player.number) == number;
            line(player, same)
        });
        let list = match ranking.best.is_empty() {
            true => muted("Nobody has played a ranked duel yet."),
            false => div().flex().flex_col().children(best),
        };
        page.child(muted(format!(
            "One against one, from anywhere. Everybody has level {RANKED_LEVEL}, no spell \
             points and no items, so only the cards and the player count. The winner takes \
             rating from the loser, and more from a better one."
        )))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(theme::title(own.rating.to_string()).text_2xl())
                                .child(theme::title(rank_of(own.rating).name)),
                        )
                        .child(muted(standing)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap_1()
                        .child(button)
                        .child(muted(waiting)),
                ),
        )
        .child(theme::title("The best players"))
        .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(rating: i32, won: u64, lost: u64) -> RankedPlayer {
        RankedPlayer {
            rating,
            won,
            lost,
            ..Default::default()
        }
    }

    #[test]
    fn a_duel_is_told_with_its_change() {
        let before = player(1040, 3, 1);
        let won = result(Some(&before), &player(1052, 4, 1));
        assert!(won.contains("1052 now (+12)") && won.contains("Card duelist"));
        let lost = result(Some(&before), &player(1020, 3, 2));
        assert!(lost.contains("(-20)") && !lost.contains("called"));
        let same = result(Some(&before), &before);
        assert!(same.contains("stays at 1040"));
        assert_eq!(result(None, &before), "Your rating is 1040.");
    }
}
