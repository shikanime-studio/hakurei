//! The story: one ordered list of steps that every player walks through.
//!
//! An original incident set in Gensokyo. The regions, their residents and the
//! duel rules come from Touhou Project (© ZUN / Team Shanghai Alice); the plot
//! and every line here are our own. Never copy text from the games or books.
//!
//! The server stores the last step a player finished, so a step id must not
//! change once it has shipped. Adding steps at the end is safe: players who
//! had finished the story continue with them. Every chapter comes with a content
//! pack, and the game without packs has no story.

use crate::campaign::{Chapter, find_chapter};
use crate::catalog::catalog;
use crate::zones::{Place, Zone, find_place};

/// One thing said, and by whom. An empty speaker is narration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub who: &'static str,
    pub text: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objective {
    /// Hear the step's lines at its place.
    Talk,
    /// Win this scenario at the step's place. The lines come before the duel.
    Win(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Stable id, saved as the player's progress.
    pub id: &'static str,
    /// The campaign chapter this step belongs to.
    pub chapter: &'static str,
    /// The id of the place where it happens (`zones::find_place`).
    pub place: &'static str,
    pub objective: Objective,
    /// What the player should do now, for the quest line of the interface.
    pub goal: &'static str,
    pub lines: &'static [Line],
    /// What is said once a duel is won. Empty for a talk.
    pub after: &'static [Line],
}

const fn line(who: &'static str, text: &'static str) -> Line {
    Line { who, text }
}

/// Said after a story duel that the player lost. The step stays open.
pub const LOST: &[Line] = &[
    line(
        "",
        "The duel goes to the other side. By the rules, nobody is hurt, only annoyed.",
    ),
    line("Reimu", "Write it down as practice. Then we go again."),
];

/// Said after a story duel that nobody won. The step stays open.
pub const DRAWN: &[Line] = &[
    line(
        "",
        "The last cards go off together, and for a while everybody is lying on the ground.",
    ),
    line("Marisa", "Does that count? Tell me that counts."),
    line("Reimu", "It doesn't count. Again."),
];

/// The whole story, in order, with the chapters of the packs.
pub fn steps() -> &'static [Step] {
    &catalog().steps
}

/// How far a player is: the id of the last step they finished, if any.
pub type Finished<'a> = Option<&'a str>;

/// Position of the first step the player has not finished. An unknown id is from
/// a pack that is gone: the story rests, so that nothing replaces what they did.
fn next_index(finished: Finished) -> usize {
    let after = |id| steps().iter().position(|s| s.id == id).map(|i| i + 1);
    finished.map_or(0, |id| after(id).unwrap_or(steps().len()))
}

/// What the player has to do now, or `None` when the story is over.
pub fn current_step(finished: Finished) -> Option<&'static Step> {
    steps().get(next_index(finished))
}

pub fn find_step(id: &str) -> Option<&'static Step> {
    steps().iter().find(|s| s.id == id)
}

/// The step that winning the duel of `step` finishes now, if any. A duel of a
/// step that is over changes nothing.
pub fn step_won(finished: Finished, step: &str) -> Option<&'static Step> {
    current_step(finished).filter(|s| s.id == step && matches!(s.objective, Objective::Win(_)))
}

/// The scenario the story asks the player to fight at `place` now, if any.
pub fn story_fight(finished: Finished, place: &str) -> Option<&'static str> {
    match current_step(finished)? {
        Step {
            place: at,
            objective: Objective::Win(scenario),
            ..
        } if *at == place => Some(scenario),
        _ => None,
    }
}

/// The chapters whose steps are all finished, oldest first. This is what
/// `available_chapters` takes.
pub fn finished_chapters(finished: Finished) -> Vec<&'static str> {
    let open = &steps()[next_index(finished)..];
    let mut chapters: Vec<&'static str> = steps().iter().map(|s| s.chapter).collect();
    chapters.dedup();
    chapters.retain(|c| open.iter().all(|s| s.chapter != *c));
    chapters
}

impl Step {
    pub fn chapter(&self) -> &'static Chapter {
        find_chapter(self.chapter).expect("checked: every step names a chapter")
    }

    /// Where the step happens.
    pub fn at(&self) -> (&'static Zone, &'static Place) {
        find_place(self.place).expect("checked: every step names a place")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::{available_chapters, chapters};
    use crate::scenarios::all_scenarios;
    use std::collections::HashSet;

    #[test]
    fn steps_are_well_formed() {
        let mut ids = HashSet::new();
        for s in steps() {
            assert!(ids.insert(s.id), "duplicate step id {}", s.id);
            assert!(find_place(s.place).is_some(), "{}: unknown place", s.id);
            assert!(!s.goal.is_empty() && !s.lines.is_empty(), "{}", s.id);
            assert!(s.chapter().zone_path.contains(&s.at().0.id), "{}", s.id);
            match s.objective {
                Objective::Talk => assert!(s.after.is_empty(), "{}", s.id),
                Objective::Win(scenario) => {
                    assert!(!s.after.is_empty(), "{}", s.id);
                    // find_scenario falls back, so look at the registry.
                    assert!(
                        all_scenarios().iter().any(|a| a.name == scenario),
                        "{}: missing scenario {scenario}",
                        s.id
                    );
                }
            }
        }
    }

    #[test]
    fn chapters_come_in_campaign_order_and_end_with_their_boss() {
        let mut order: Vec<_> = steps().iter().map(|s| s.chapter).collect();
        order.dedup();
        let campaign: Vec<_> = chapters().iter().map(|c| c.id).collect();
        assert_eq!(order, campaign);
        for c in chapters() {
            let last_duel = steps().iter().rev().find_map(|s| match s.objective {
                Objective::Win(scenario) if s.chapter == c.id => Some(scenario),
                _ => None,
            });
            assert_eq!(last_duel, Some(c.boss_encounter), "{}", c.id);
        }
    }

    #[test]
    fn progress_moves_one_step_at_a_time() {
        let mut finished: Option<&str> = None;
        for s in steps() {
            assert_eq!(current_step(finished), Some(s));
            if let Objective::Win(scenario) = s.objective {
                assert_eq!(step_won(finished, s.id), Some(s));
                assert_eq!(story_fight(finished, s.place), Some(scenario));
                assert_eq!(story_fight(finished, "village_well"), None);
            }
            finished = Some(s.id);
            assert_eq!(step_won(finished, s.id), None);
        }
        assert_eq!(current_step(finished), None);
        assert_eq!(finished_chapters(finished).len(), chapters().len());
        assert_eq!(current_step(Some("from a pack that is gone")), None);
    }

    #[test]
    fn the_boss_duel_opens_the_next_chapter() {
        assert!(finished_chapters(Some("mansion_library")).is_empty());
        let done = finished_chapters(Some("mansion_duel"));
        assert_eq!(done, ["ch1_th06"]);
        assert_eq!(available_chapters(&done).len(), 2);
    }
}
