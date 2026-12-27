//! The story: one ordered list of steps that every player walks through.
//!
//! An original incident set in Gensokyo. The regions, their residents and the
//! duel rules come from Touhou Project (© ZUN / Team Shanghai Alice); the plot
//! and every line here are our own. Never copy text from the games or books.
//!
//! The server stores the last step a player finished, so a step id must not
//! change once it has shipped. Adding steps at the end is safe: players who
//! had finished the story continue with them.

use crate::campaign::{Chapter, find_chapter};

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
    /// Win this scenario in the step's zone. The lines come before the duel.
    Win(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Stable id, saved as the player's progress.
    pub id: &'static str,
    /// The campaign chapter this step belongs to.
    pub chapter: &'static str,
    pub zone: &'static str,
    /// The place inside the zone.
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

const CH1: &str = "ch1_th06";
const CH2: &str = "ch2_th07";

/// The whole story, in order.
pub const STEPS: &[Step] = &[
    // --- Chapter 1: The Nameless Cards ------------------------------------
    Step {
        id: "shrine_ledger",
        chapter: CH1,
        zone: "hakurei_shrine",
        place: "shrine_reimu",
        objective: Objective::Talk,
        goal: "Speak to Reimu at the Hakurei Shrine.",
        lines: &[
            line(
                "",
                "Reimu has laid her spell cards out on the veranda. The top one is blank.",
            ),
            line(
                "Reimu",
                "You're the one who asked to keep the shrine's records? Good. Record this.",
            ),
            line(
                "Reimu",
                "I declared this card yesterday. Today it has no name. The power's still in it, but nobody can call it.",
            ),
            line(
                "Reimu",
                "That's worse than it sounds. You say the name, the other side hears it, and then it's a duel. Without the name it's just somebody getting hurt.",
            ),
            line(
                "",
                "You copy the name into the shrine's ledger from memory. On the card, the letters come back.",
            ),
            line(
                "Reimu",
                "...Huh. So a name holds if you've written it down. You're coming with me, then.",
            ),
            line(
                "Reimu",
                "Marisa will be in the forest, and she'll have made it worse. We start there.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "forest_double",
        chapter: CH1,
        zone: "forest_of_magic",
        place: "forest_marisa",
        objective: Objective::Win("skirmish"),
        goal: "Find Marisa in the Forest of Magic and win the duel there.",
        lines: &[
            line(
                "Marisa",
                "Don't come any closer! Or do, I could use a hand. There's two of her.",
            ),
            line(
                "Cirno",
                "I made a me out of ice! It was a spell card. Then the card forgot what it was called, and now she won't stop.",
            ),
            line(
                "The other Cirno",
                "She's the ice one. I'm the strongest one.",
            ),
            line(
                "Marisa",
                "Can't end a card nobody can name. So we do it the old way. Got my cards in that book of yours, record keeper?",
            ),
        ],
        after: &[
            line(
                "Cirno",
                "That doesn't count! I had two of me and one of us wasn't ready!",
            ),
            line(
                "Marisa",
                "Mine went blank as well. I figured somebody had borrowed the names. You know, borrowed.",
            ),
            line("Reimu", "You'd recognise the method."),
            line(
                "Marisa",
                "I'd leave a note! Try the lake. The fairies there have been selling blank cards to the mansion.",
            ),
        ],
    },
    Step {
        id: "lake_market",
        chapter: CH1,
        zone: "misty_lake",
        place: "lake_shore",
        objective: Objective::Win("misty_lake"),
        goal: "Stop the blank card trade on the shore of the Misty Lake.",
        lines: &[
            line(
                "",
                "On the shore, blank cards are pinned under stones in neat rows. A sign says: ONE CARD, ONE SWEET.",
            ),
            line(
                "The other Cirno",
                "Welcome to our shop! We have nothing, and lots of it.",
            ),
            line(
                "Cirno",
                "The lady in the mansion buys them all. She says a card with no name is a card nobody owns.",
            ),
            line("Reimu", "Shop's closed."),
        ],
        after: &[
            line(
                "The other Cirno",
                "Everyone wants to know which of us is the real one. Nobody asks what I'm called.",
            ),
            line("Cirno", "You're called me!"),
            line("", "You leave a line empty in the ledger. It seems polite."),
        ],
    },
    Step {
        id: "mansion_gate",
        chapter: CH1,
        zone: "scarlet_devil_mansion",
        place: "mansion_gate",
        objective: Objective::Win("sdm_front_garden"),
        goal: "Get past the gatekeeper of the Scarlet Devil Mansion.",
        lines: &[
            line(
                "Meiling",
                "Sorry, no visitors! The mistress is naming things, and she wants quiet for it.",
            ),
            line("Marisa", "Naming what?"),
            line(
                "Meiling",
                "Everything, by the sound of it. I'd step aside, but I was awake when you got here, so I'm obliged.",
            ),
        ],
        after: &[
            line(
                "Meiling",
                "Good form, all of you! Go on in. If anyone asks, I was asleep.",
            ),
            line(
                "Meiling",
                "Oh, and try the library before the hall. Miss Patchouli hasn't slept in days. She says the ink is wrong.",
            ),
        ],
    },
    Step {
        id: "mansion_library",
        chapter: CH1,
        zone: "scarlet_devil_mansion",
        place: "mansion_library",
        objective: Objective::Talk,
        goal: "Ask Patchouli about the ink in the mansion's library.",
        lines: &[
            line(
                "Patchouli",
                "Keep your voices down. And keep Marisa where I can see her.",
            ),
            line(
                "Patchouli",
                "I tested the cards Remi bought. Nothing was erased. Erasing leaves a scar on the paper, and there is none.",
            ),
            line(
                "Patchouli",
                "The names were signed out, like books from a library. A borrower, a date, and a promise to return them.",
            ),
            line("Reimu", "Signed out by who?"),
            line(
                "Patchouli",
                "The signature is too cold to read. My thermometer broke. I would look for somebody with no body heat.",
            ),
            line("Marisa", "And Remilia?"),
            line(
                "Patchouli",
                "Remi just thinks an ownerless thing is hers. She is behind you, by the way.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "mansion_duel",
        chapter: CH1,
        zone: "scarlet_devil_mansion",
        place: "mansion_library",
        objective: Objective::Win("scarlet_devil_mansion"),
        goal: "Win back the blank cards from Remilia Scarlet.",
        lines: &[
            line(
                "Remilia",
                "Four hundred cards without a name, and every one of them bought fairly. By next week all of Gensokyo will duel with Scarlet cards.",
            ),
            line("Reimu", "People need those back."),
            line(
                "Remilia",
                "Then people should have held on to them. I have even hired a fairy who comes without a name. She was half price.",
            ),
            line("The other Cirno", "I got a hat!"),
            line(
                "Remilia",
                "Declare your cards, shrine maiden. If you still can.",
            ),
        ],
        after: &[
            line(
                "Remilia",
                "Hmph. Take them. Half of what I wrote on them had faded by breakfast anyway.",
            ),
            line(
                "Remilia",
                "Do you see what that means? The names I gave did not stick, because the old ones are still in use. Somewhere, somebody is answering to them.",
            ),
            line("Reimu", "Answering to them..."),
            line(
                "Marisa",
                "People, then. Somebody's using card names as people's names.",
            ),
            line(
                "Reimu",
                "The village keeps the list of who's who. Come on, record keeper. Your kind of place.",
            ),
        ],
    },
    // --- Chapter 2: The Borrowed Names ------------------------------------
    Step {
        id: "village_school",
        chapter: CH2,
        zone: "human_village",
        place: "village_school",
        objective: Objective::Talk,
        goal: "Ask Keine at the village school who might be missing a name.",
        lines: &[
            line(
                "Keine",
                "Someone using a card's name as their own? Nobody living. I call the register here every morning, and everyone answers.",
            ),
            line(
                "Keine",
                "But the children play a game lately. They stand at the edge of the bamboo and shout the names of spell cards, and wait.",
            ),
            line("Marisa", "Wait for what?"),
            line(
                "Keine",
                "To be answered. They tell me that somebody always does, and always very politely.",
            ),
            line(
                "Keine",
                "Speak to the Hieda house. If it concerns those who don't answer my register, it is her book you need.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "village_archive",
        chapter: CH2,
        zone: "human_village",
        place: "village_archive",
        objective: Objective::Talk,
        goal: "Look through the records of the Hieda house with Akyuu.",
        lines: &[
            line(
                "Akyuu",
                "So you are the shrine's new record keeper. Then you will understand this page better than Reimu.",
            ),
            line(
                "",
                "The page is a list from a hard winter, long ago. Some of the lines hold only a date.",
            ),
            line(
                "Akyuu",
                "Travellers. Foundlings. A child who lived for two days. They were buried properly, but nobody knew what to write.",
            ),
            line(
                "Akyuu",
                "I remember every one of these gaps. In all this time, I have never been able to fill one.",
            ),
            line("Reimu", "And the dead without a name..."),
            line(
                "Akyuu",
                "Cannot be called. Not for a prayer, and not for a feast. If they are answering now, somebody lent them something to answer to.",
            ),
            line(
                "Akyuu",
                "The way to the Netherworld is open past the bamboo forest. Take a guide, or you will only find more bamboo.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "bamboo_chase",
        chapter: CH2,
        zone: "bamboo_forest",
        place: "bamboo_guide",
        objective: Objective::Win("bamboo_forest"),
        goal: "Meet Mokou in the Bamboo Forest of the Lost.",
        lines: &[
            line(
                "Mokou",
                "Netherworld? I can walk you to the edge. I'm not much use there myself.",
            ),
            line(
                "Mokou",
                "You were followed, by the way. Small, loud, carries a parasol at night.",
            ),
            line(
                "Remilia",
                "I was not following. I was arriving, slowly, from behind.",
            ),
            line(
                "Remilia",
                "Whoever took those names stole them out from under my nose. I will be the one to catch them. You may watch.",
            ),
            line("Mokou", "Settle it here. The bamboo grows back."),
        ],
        after: &[
            line(
                "Remilia",
                "Fine! But I want it written in your ledger that I was tired from the walk.",
            ),
            line("Mokou", "Write down that she asked me for directions."),
            line(
                "Mokou",
                "Straight on from here. When it gets cold and the petals start going up instead of down, that's the stairs.",
            ),
        ],
    },
    Step {
        id: "netherworld_stairs",
        chapter: CH2,
        zone: "netherworld",
        place: "netherworld_steps",
        objective: Objective::Win("netherworld_steps"),
        goal: "Climb the stairs of the Netherworld past Youmu.",
        lines: &[
            line(
                "Youmu",
                "Stop there, please. Lady Yuyuko is holding a feast, and it is by invitation.",
            ),
            line("Marisa", "How many guests?"),
            line(
                "Youmu",
                "Four hundred and six. I wrote the place cards. Every one of them has a name on it, and it took me all week.",
            ),
            line("Reimu", "Those names are ours."),
            line(
                "Youmu",
                "They are borrowed! She promised to give them back. If you go up now, they'll be taken away before anyone has been called.",
            ),
            line(
                "Youmu",
                "I can't let you do that. I'm sorry. I really did work very hard on those place cards.",
            ),
        ],
        after: &[
            line(
                "Youmu",
                "...You could have broken my place cards, and you walked around them.",
            ),
            line(
                "Youmu",
                "Go up, then. But please, let her explain it to you. She'll make it sound like a joke. It isn't one.",
            ),
        ],
    },
    Step {
        id: "netherworld_feast",
        chapter: CH2,
        zone: "netherworld",
        place: "netherworld_tree",
        objective: Objective::Win("netherworld_boss"),
        goal: "Face Yuyuko under the great cherry tree.",
        lines: &[
            line(
                "",
                "Lanterns hang from the bare tree. At the long tables, hundreds of small lights sit behind hundreds of place cards.",
            ),
            line(
                "Yuyuko",
                "Oh, more guests! I'm afraid the dumplings are finished. I was hungry, and they were right there.",
            ),
            line(
                "Reimu",
                "You took the names off every spell card in Gensokyo for a party.",
            ),
            line(
                "Yuyuko",
                "For one evening. They have been dead such a long time, and nobody has ever called them to the table. It seemed rude.",
            ),
            line(
                "Yuyuko",
                "A card's name is made to be called out loud. I couldn't think of a better sort to lend them.",
            ),
            line(
                "Reimu",
                "Down there nobody can duel properly. Someone's going to get hurt.",
            ),
            line(
                "Yuyuko",
                "Yes. I did hope you would hurry. But I have only got as far as the soup, and I won't send them home hungry.",
            ),
            line(
                "Yuyuko",
                "So let us do it by the rules. Win, and the names go back tonight.",
            ),
        ],
        after: &[
            line(
                "Yuyuko",
                "How lovely. Four hundred people just watched their first duel, and somebody called out every card.",
            ),
            line(
                "Yuyuko",
                "A promise is a promise. They'll be nobody again by morning. It was a good evening, though, wasn't it?",
            ),
            line(
                "",
                "You open the ledger. There are a great many empty lines left in it.",
            ),
            line(
                "Marisa",
                "Hey. A name holds if the record keeper writes it down. Right?",
            ),
            line(
                "Reimu",
                "...They'd have to be new ones. We're not borrowing anything.",
            ),
            line("Yuyuko", "Youmu! Bring more ink. And more soup."),
        ],
    },
    Step {
        id: "village_names",
        chapter: CH2,
        zone: "human_village",
        place: "village_archive",
        objective: Objective::Talk,
        goal: "Bring the ledger to Akyuu in the Human Village.",
        lines: &[
            line(
                "",
                "It takes until dawn. You ask each light what it liked, and write down what fits.",
            ),
            line(
                "Akyuu",
                "Four hundred and six. Read them to me slowly, please. I only need to hear them once.",
            ),
            line(
                "",
                "She writes the first one next to a date from a hard winter. Then she has to stop for a moment.",
            ),
            line(
                "Akyuu",
                "I have carried those gaps through more than one life. Thank you. They are lighter with something in them.",
            ),
            line("Akyuu", "You wrote four hundred and seven, though."),
            line(
                "The other Cirno",
                "That one's me! I'm Rime. I'm not the strongest. I'm the second strongest, and I'm the only Rime.",
            ),
            line("Cirno", "I helped pick it. She can keep the hat."),
        ],
        after: &[],
    },
    Step {
        id: "shrine_epilogue",
        chapter: CH2,
        zone: "hakurei_shrine",
        place: "shrine_reimu",
        objective: Objective::Talk,
        goal: "Return to Reimu at the Hakurei Shrine.",
        lines: &[
            line(
                "Reimu",
                "Every card in the shrine has its name back. The donation box is still empty, so things are normal.",
            ),
            line(
                "Marisa",
                "I brought sake. I also brought back three of Patchouli's books, so write that down before she says I didn't.",
            ),
            line(
                "Reimu",
                "There's one thing. I checked the ledger against Yuyuko's place cards. She borrowed four hundred and six names.",
            ),
            line("Reimu", "Four hundred and seven cards went blank."),
            line(
                "",
                "One card on the veranda is still white. When you hold a brush over it, the ink pulls away from the paper.",
            ),
            line(
                "Reimu",
                "Somebody else took that one, and they didn't promise to give it back.",
            ),
            line(
                "Reimu",
                "Leave it for tomorrow. Tonight you're a guest. Sit down, record keeper.",
            ),
        ],
        after: &[],
    },
];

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

/// How far a player is: the id of the last step they finished, if any.
pub type Finished<'a> = Option<&'a str>;

/// Position of the first step the player has not finished.
fn next_index(finished: Finished) -> usize {
    finished
        .and_then(|id| STEPS.iter().position(|s| s.id == id))
        .map_or(0, |i| i + 1)
}

/// What the player has to do now, or `None` when the story is over. An id that
/// no longer exists starts the story again.
pub fn current_step(finished: Finished) -> Option<&'static Step> {
    STEPS.get(next_index(finished))
}

pub fn find_step(id: &str) -> Option<&'static Step> {
    STEPS.iter().find(|s| s.id == id)
}

/// The step that winning `scenario` finishes now, if any.
pub fn step_won(finished: Finished, scenario: &str) -> Option<&'static Step> {
    current_step(finished).filter(|s| matches!(s.objective, Objective::Win(s) if s == scenario))
}

/// The scenario the story asks the player to fight in `zone` now, if any.
pub fn story_fight(finished: Finished, zone: &str) -> Option<&'static str> {
    match current_step(finished)? {
        Step {
            zone: at,
            objective: Objective::Win(scenario),
            ..
        } if *at == zone => Some(scenario),
        _ => None,
    }
}

/// The chapters whose steps are all finished, oldest first. This is what
/// `available_chapters` takes.
pub fn finished_chapters(finished: Finished) -> Vec<&'static str> {
    let open = &STEPS[next_index(finished)..];
    let mut chapters: Vec<&'static str> = STEPS.iter().map(|s| s.chapter).collect();
    chapters.dedup();
    chapters.retain(|c| open.iter().all(|s| s.chapter != *c));
    chapters
}

impl Step {
    pub fn chapter(&self) -> &'static Chapter {
        find_chapter(self.chapter).expect("tested: every step names a chapter")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::{CHAPTERS, available_chapters};
    use crate::scenarios::{all_scenarios, find_zone};
    use std::collections::HashSet;

    #[test]
    fn steps_are_well_formed() {
        let mut ids = HashSet::new();
        for s in STEPS {
            assert!(ids.insert(s.id), "duplicate step id {}", s.id);
            assert!(find_zone(s.zone).is_some(), "{}: unknown zone", s.id);
            assert!(!s.goal.is_empty() && !s.lines.is_empty(), "{}", s.id);
            assert!(s.chapter().zone_path.contains(&s.zone), "{}", s.id);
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
        let mut order: Vec<_> = STEPS.iter().map(|s| s.chapter).collect();
        order.dedup();
        let campaign: Vec<_> = CHAPTERS.iter().map(|c| c.id).collect();
        assert_eq!(order, campaign);
        for c in CHAPTERS {
            let last_duel = STEPS.iter().rev().find_map(|s| match s.objective {
                Objective::Win(scenario) if s.chapter == c.id => Some(scenario),
                _ => None,
            });
            assert_eq!(last_duel, Some(c.boss_encounter), "{}", c.id);
        }
    }

    /// Every zone of the story can be reached from the one before it.
    #[test]
    fn the_story_can_be_walked() {
        let mut here = crate::ZONE_SHRINE;
        for s in STEPS {
            let mut seen = HashSet::from([here]);
            let mut open = vec![here];
            while let Some(zone) = open.pop() {
                for next in find_zone(zone).unwrap().links {
                    if seen.insert(next) {
                        open.push(next);
                    }
                }
            }
            assert!(seen.contains(s.zone), "{} -> {}", here, s.zone);
            here = s.zone;
        }
    }

    #[test]
    fn progress_moves_one_step_at_a_time() {
        let mut finished: Option<&str> = None;
        for s in STEPS {
            assert_eq!(current_step(finished), Some(s));
            if let Objective::Win(scenario) = s.objective {
                assert_eq!(step_won(finished, scenario), Some(s));
                assert_eq!(story_fight(finished, s.zone), Some(scenario));
                assert_eq!(story_fight(finished, "human_village"), None);
            }
            assert_eq!(step_won(finished, "no_such_duel"), None);
            finished = Some(s.id);
        }
        assert_eq!(current_step(finished), None);
        assert_eq!(finished_chapters(finished).len(), CHAPTERS.len());
        assert_eq!(current_step(Some("removed")), STEPS.first());
    }

    #[test]
    fn the_boss_duel_opens_the_next_chapter() {
        assert!(finished_chapters(Some("mansion_library")).is_empty());
        let done = finished_chapters(Some("mansion_duel"));
        assert_eq!(done, ["ch1_th06"]);
        assert_eq!(available_chapters(&done).len(), 2);
    }
}
