//! The window with the weekly newspaper of the tengu.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, rgb,
};
use hakurei_client::world::{Newspaper, Player};
use hakurei_content::{fight_place, find_side, find_zone};
use tokio::sync::mpsc;

use crate::social_link::{SocialCommand, SocialUpdate};
use crate::theme;

pub struct NewspaperWindow {
    /// Not known until the server has told it.
    paper: Option<Newspaper>,
    commands: mpsc::UnboundedSender<SocialCommand>,
}

/// Where a duel is fought, for a sentence.
fn duel(scenario: &str) -> Option<String> {
    let (zone, place) = fight_place(scenario)?;
    Some(format!("{} ({})", place.name, zone.name))
}

fn names(players: &[Player]) -> String {
    let names: Vec<_> = players.iter().map(|player| player.name.as_str()).collect();
    names.join(" and ")
}

fn first_wins(paper: &Newspaper) -> Vec<String> {
    let wins = paper.first_wins.iter().filter_map(|win| {
        let duel = duel(&win.scenario)?;
        let names = names(&win.winners);
        Some(format!("{names} won a duel nobody had won before: {duel}."))
    });
    wins.collect()
}

fn hardest(paper: &Newspaper) -> Vec<String> {
    let duels = paper.hardest.iter().filter_map(|count| {
        let duel = duel(&count.scenario)?;
        let (lost, all) = (count.lost, count.won + count.lost);
        Some(match count.won {
            0 => format!("{duel}: nobody won, in {all} tries."),
            _ => format!("{duel}: {lost} of {all} were lost."),
        })
    });
    duels.collect()
}

fn faith(paper: &Newspaper) -> Vec<String> {
    let regions = paper.contests.iter().filter_map(|contest| {
        let zone = find_zone(&contest.zone)?.name;
        let standings = contest.standings.iter();
        let counts = standings.filter_map(|s| Some((find_side(&s.side)?, s.faith)));
        let mut counts: Vec<_> = counts.collect();
        counts.sort_by_key(|(_, faith)| std::cmp::Reverse(*faith));
        let numbers: Vec<_> = counts.iter().map(|(_, faith)| faith.to_string()).collect();
        let numbers = numbers.join(" to ");
        let all: u64 = counts.iter().map(|(_, faith)| faith).sum();
        Some(match find_side(&contest.leader) {
            Some(side) => format!("{zone}: {} won, {numbers}.", side.name.to_lowercase()),
            None if all == 0 => format!("{zone}: nobody earned any faith."),
            None => format!("{zone}: a tie, {numbers}. Nobody leads there."),
        })
    });
    regions.collect()
}

fn thanks(paper: &Newspaper) -> Vec<String> {
    let donors = paper.donors.iter().filter_map(|donor| {
        let name = &donor.player.as_ref()?.name;
        Some(format!("{name} gave {} offerings.", donor.offerings))
    });
    donors.collect()
}

fn column(title: &'static str, lines: Vec<String>, nothing: &'static str) -> AnyElement {
    let empty = lines.is_empty().then(|| soft(nothing));
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(theme::title(title).text_lg())
        .children(empty)
        .children(lines.into_iter().map(|line| div().text_sm().child(line)))
        .into_any_element()
}

fn soft(text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .text_sm()
        .text_color(rgb(theme::SUMI_SOFT))
        .child(text)
}

impl NewspaperWindow {
    pub fn new(commands: mpsc::UnboundedSender<SocialCommand>) -> Self {
        Self {
            paper: None,
            commands,
        }
    }

    pub fn apply(&mut self, update: &SocialUpdate) {
        if let SocialUpdate::Newspaper(paper) = update {
            self.paper = Some(paper.clone());
        }
    }

    /// Get an issue, or the latest one with 0.
    pub fn read(&self, issue: u32) {
        let _ = self.commands.send(SocialCommand::ReadNewspaper(issue));
    }
}

impl Render for NewspaperWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let issue = self.paper.as_ref().map_or(0, |paper| paper.issue);
        let latest = self.paper.as_ref().map_or(0, |paper| paper.latest);
        let head = div()
            .pb_2()
            .border_b_2()
            .border_color(rgb(theme::SUMI))
            .flex()
            .items_baseline()
            .justify_between()
            .child(theme::title("Bunbunmaru Newspaper").text_2xl())
            .children((issue > 0).then(|| soft(format!("No. {issue}"))));
        let page = theme::paper().w(px(560.0)).p_5().flex().flex_col().gap_4();
        let page = match &self.paper {
            None => page
                .child(head)
                .child(soft("The crow with the paper has not arrived yet.")),
            Some(paper) if paper.issue == 0 => page.child(head).child(soft(
                "The first issue is still at the printer's. It comes out on Monday, with \
                 everything that happens until then.",
            )),
            Some(paper) => page
                .child(head)
                .child(soft(match paper.duels {
                    0 => "A week without a single duel. The editor blames the weather.".into(),
                    1 => "One duel was fought in this week.".to_string(),
                    duels => format!("{duels} duels were fought in this week."),
                }))
                .child(column(
                    "First in Gensokyo",
                    first_wins(paper),
                    "Nobody won anything new.",
                ))
                .child(column(
                    "The hardest duels",
                    hardest(paper),
                    "Nobody lost, or nobody admits it.",
                ))
                .children((!paper.contests.is_empty()).then(|| {
                    column(
                        "The contest for faith",
                        faith(paper),
                        "Nobody asked the gods.",
                    )
                }))
                .child(column(
                    "The shrine gives thanks",
                    thanks(paper),
                    "The donation box stayed empty. Reimu has no comment.",
                ))
                .children((paper.offerings > 0).then(|| {
                    soft(format!(
                        "{} offerings were in the box in the end.",
                        paper.offerings
                    ))
                })),
        };
        let turn = |id: &'static str, label: &'static str, to: Option<u32>| match to {
            Some(to) => theme::secondary(id, label)
                .on_click(cx.listener(move |window, _, _, _| window.read(to))),
            None => theme::secondary(id, label).opacity(0.4),
        };
        let older = turn("older", "Older", (issue > 1).then(|| issue - 1));
        let newer = turn("newer", "Newer", (issue < latest).then(|| issue + 1));
        let turns = (latest > 1).then(|| div().flex().justify_between().child(older).child(newer));
        div().flex().flex_col().gap_3().child(page).children(turns)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_client::world::{Contest, Donor, DuelCount, FirstWin, Standing};

    fn player(name: &str) -> Player {
        Player {
            number: 1,
            name: name.into(),
        }
    }

    fn contest(zone: &str, [magicians, mountain]: [u64; 2], leader: &str) -> Contest {
        let standing = |side: &str, faith| Standing {
            side: side.into(),
            faith,
        };
        Contest {
            zone: zone.into(),
            standings: vec![
                standing("magicians", magicians),
                standing("mountain", mountain),
            ],
            leader: leader.into(),
        }
    }

    #[test]
    fn the_paper_says_what_happened() {
        let paper = Newspaper {
            first_wins: vec![
                FirstWin {
                    scenario: "misty_lake".into(),
                    winners: vec![player("Ann"), player("Bo")],
                },
                FirstWin {
                    scenario: "from_a_newer_server".into(),
                    winners: vec![player("Ann")],
                },
            ],
            hardest: vec![
                DuelCount {
                    scenario: "misty_lake".into(),
                    won: 1,
                    lost: 4,
                },
                DuelCount {
                    scenario: "misty_lake".into(),
                    won: 0,
                    lost: 3,
                },
            ],
            donors: vec![Donor {
                player: Some(player("Ann")),
                offerings: 40,
            }],
            contests: vec![
                contest("forest_of_magic", [12, 30], "mountain"),
                contest("youkai_mountain", [4, 4], ""),
                contest("youkai_mountain", [0, 0], ""),
            ],
            ..Default::default()
        };
        let told = [
            "Forest of Magic: the mountain folk won, 30 to 12.",
            "Youkai Mountain: a tie, 4 to 4. Nobody leads there.",
            "Youkai Mountain: nobody earned any faith.",
        ];
        assert_eq!(faith(&paper), told);
        let lake = "Frozen shallows (Misty Lake)";
        let won = format!("Ann and Bo won a duel nobody had won before: {lake}.");
        assert_eq!(first_wins(&paper), [won]);
        let lost = [
            format!("{lake}: 4 of 5 were lost."),
            format!("{lake}: nobody won, in 3 tries."),
        ];
        assert_eq!(hardest(&paper), lost);
        assert_eq!(thanks(&paper), ["Ann gave 40 offerings."]);
    }
}
