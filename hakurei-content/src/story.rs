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

const CH1: &str = "ch1_th06";
const CH2: &str = "ch2_th07";
const CH3: &str = "ch3_th08";

/// The whole story, in order.
pub const STEPS: &[Step] = &[
    // --- Chapter 1: The Nameless Cards ------------------------------------
    Step {
        id: "shrine_ledger",
        chapter: CH1,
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
                "Remi just thinks that an ownerless thing is hers. She is in the hall, practising her signature.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "mansion_duel",
        chapter: CH1,
        place: "mansion_hall",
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
    // --- Chapter 3: The Night Without an End ------------------------------
    Step {
        id: "night_feast",
        chapter: CH3,
        place: "shrine_reimu",
        objective: Objective::Talk,
        goal: "Ask Reimu why the feast at the shrine is not over.",
        lines: &[
            line(
                "",
                "The feast is still going. The soup is hot, the sake is cold, and the moon is exactly where you left it.",
            ),
            line(
                "Marisa",
                "I've said goodnight four times. Every time I get to the stairs, I remember one more story.",
            ),
            line(
                "Reimu",
                "I've washed the same bowl nine times. It keeps being somebody's turn to eat.",
            ),
            line(
                "",
                "The white card is still on the veranda. Reimu turns it over, and the back is white too.",
            ),
            line(
                "Reimu",
                "I know which one this is now. I call it last, after every feast, and everyone finds their shoes and goes home.",
            ),
            line(
                "Marisa",
                "And without it, nothing finishes. It was fun for a while.",
            ),
            line(
                "Reimu",
                "Tomorrow can't come until tonight leaves. Start in the village. I can hear the school bell from here.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "night_lesson",
        chapter: CH3,
        place: "village_school",
        objective: Objective::Talk,
        goal: "Ask Keine why the school bell keeps ringing.",
        lines: &[
            line(
                "Keine",
                "Class is dismissed. ...Class is dismissed. You see? They stand up, they bow, and they sit down again.",
            ),
            line(
                "",
                "A boy in the front row has had his hand up since sunset. He has forgotten the question.",
            ),
            line(
                "Keine",
                "It's the whole village. The tofu seller can't sell his last block, and two old men have been one move from the end of their game since supper.",
            ),
            line(
                "Marisa",
                "So time's stopped. I know exactly one maid who does that.",
            ),
            line(
                "Keine",
                "Be careful. I teach history, and a great deal of it is somebody being certain too early.",
            ),
            line(
                "Keine",
                "And look out for old Tane, please. She went for her walk at moonrise, and her granddaughter is still keeping the rice warm.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "night_clock",
        chapter: CH3,
        place: "mansion_clock",
        objective: Objective::Talk,
        goal: "Question Sakuya at the stopped clock in the Scarlet Devil Mansion.",
        lines: &[
            line(
                "Sakuya",
                "If this is about the night, you are the third to ask. Meiling was the first two.",
            ),
            line(
                "Marisa",
                "You stop time. The clock's stopped. I'm not great at sums, but.",
            ),
            line(
                "Sakuya",
                "I stop it for as long as it takes to lay a table. Then I start it again, or the tea would never brew.",
            ),
            line(
                "",
                "She winds the clock to show you. The hand climbs to the top of the hour, looks over the edge, and stays there.",
            ),
            line(
                "Sakuya",
                "Time is running. Things come as far as their end, and then they don't go in.",
            ),
            line(
                "Sakuya",
                "My mistress adores it. If I were you, I would ask somebody who has had enough of long nights.",
            ),
            line("Reimu", "...Mokou."),
        ],
        after: &[],
    },
    Step {
        id: "night_fire",
        chapter: CH3,
        place: "bamboo_guide",
        objective: Objective::Win("bamboo_fire"),
        goal: "Follow the firelight to Mokou in the Bamboo Forest of the Lost.",
        lines: &[
            line(
                "",
                "The bamboo is lit from the inside. Something flies up, burns out, comes down, and starts again.",
            ),
            line(
                "Mokou",
                "Oh good, new people. I've been in the same fight since moonrise, and she went in to have tea.",
            ),
            line("Reimu", "Who did?"),
            line(
                "Mokou",
                "The princess at Eientei. We fight, one of us loses, we go home sore. Tonight nobody loses. It only goes round.",
            ),
            line("Marisa", "I'd have thought you would like that."),
            line("Mokou", "Losing is the good part. You get to stop."),
            line(
                "Mokou",
                "I'm too warm to sit down now. Knock the fire out of me, and I'll show you her gate.",
            ),
        ],
        after: &[
            line(
                "Mokou",
                "Ha! Flat on my back. I'd forgotten how nice the moss is.",
            ),
            line(
                "",
                "You write down who won, and the line stays put. It may be the first thing to finish all night.",
            ),
            line(
                "Mokou",
                "Huh. So it holds if you write it. Then keep that brush wet, because the rest of it is in that house.",
            ),
            line(
                "Mokou",
                "There was an old woman on the path earlier, with a box under her arm. She knew the way better than I do.",
            ),
        ],
    },
    Step {
        id: "eientei_gate",
        chapter: CH3,
        place: "eientei_gate",
        objective: Objective::Win("eientei_gate"),
        goal: "Get past Reisen and Tewi at the gate of Eientei.",
        lines: &[
            line(
                "Reisen",
                "Eientei is closed for the night! I mean, it's been open all night. I mean, please go home.",
            ),
            line(
                "Tewi",
                "She's been saying that for hours. I've been selling tickets.",
            ),
            line("Reimu", "Somebody in there has a card of mine."),
            line(
                "Reisen",
                "I don't know about a card. I was told that nobody disturbs the princess and her guest.",
            ),
            line(
                "Tewi",
                "Watch your feet, by the way. I dug some holes. I'd say where, but then it wouldn't be fair on the others.",
            ),
            line("Marisa", "How many holes?"),
            line("Tewi", "It's been a very long night."),
        ],
        after: &[
            line(
                "Reisen",
                "I looked you straight in the eyes, and you still walked in a straight line. How?",
            ),
            line(
                "Tewi",
                "There's a dry path on the left. That's my good deed, so write it down. I don't do many.",
            ),
            line(
                "Reisen",
                "Please talk to my teacher first. She isn't angry. She has stopped correcting me, and it's frightening.",
            ),
        ],
    },
    Step {
        id: "eientei_clinic",
        chapter: CH3,
        place: "eientei_clinic",
        objective: Objective::Talk,
        goal: "Speak to Eirin at the clinic of Eientei.",
        lines: &[
            line(
                "Eirin",
                "An old woman from the village comes here at every full moon, for her knees. Afterwards she plays the shell game with the princess.",
            ),
            line(
                "Eirin",
                "They have done so for sixty years. Tonight she said that this visit is the last. The walk has grown longer than she is.",
            ),
            line(
                "Eirin",
                "The princess has never run out of anything before. She asked me how to keep a game from ending.",
            ),
            line(
                "Eirin",
                "I had no answer. But the names were coming loose all over Gensokyo just then, and she found one on your veranda.",
            ),
            line("Reimu", "And you let her."),
            line(
                "Eirin",
                "I can cure most things. I looked at the two of them, and I did not have the heart to cure that.",
            ),
            line(
                "Eirin",
                "Go round by the veranda. And knock, please. They are still playing.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "eientei_moon",
        chapter: CH3,
        place: "eientei_moon",
        objective: Objective::Win("eientei_moon"),
        goal: "Ask Kaguya for the last card on the veranda of Eientei.",
        lines: &[
            line(
                "",
                "Painted shells lie between a princess and a very old woman. All but two have been turned over.",
            ),
            line(
                "Kaguya",
                "You're just in time. Tane is about to win. She has been about to win for quite a while.",
            ),
            line(
                "Tane",
                "I keep reaching for it, and it keeps being her turn.",
            ),
            line(
                "Reimu",
                "Everybody down there is stuck at the end of something, because of you.",
            ),
            line(
                "Kaguya",
                "I know. I can hear the bell. But they will all have another evening, and I only wanted to keep the one.",
            ),
            line("Tane", "Princess. I would like to know who won."),
            line(
                "Kaguya",
                "...So would I. Then it shall be a proper ending, with everything I have. Eirin, would you?",
            ),
        ],
        after: &[
            line(
                "",
                "Kaguya holds out the card herself. You write its name, and this time the ink lies down and stays.",
            ),
            line(
                "Marisa",
                "\"Everybody Home.\" That's all it says? It isn't much of an attack.",
            ),
            line("Kaguya", "It was the strongest one in the pile."),
            line("", "Tane turns over the last two shells. They match."),
            line(
                "Tane",
                "There. I never could keep count, so write this one down. I won the last one.",
            ),
            line(
                "Kaguya",
                "I will remember it for as long as I remember anything. For once, that is a promise I can keep.",
            ),
            line(
                "",
                "Above the bamboo, the moon remembers where it was going.",
            ),
        ],
    },
    Step {
        id: "night_road",
        chapter: CH3,
        place: "bamboo_guide",
        objective: Objective::Talk,
        goal: "Walk Tane home with Mokou.",
        lines: &[
            line(
                "",
                "Mokou carries Tane on her back. Between the stalks, the sky is turning grey.",
            ),
            line(
                "Tane",
                "You carried me out of here when I was six. You haven't changed at all. Not even the trousers.",
            ),
            line("Mokou", "They're good trousers."),
            line("Tane", "Will she be all right, the princess?"),
            line(
                "Mokou",
                "She'll be in a foul mood at the next full moon. So I'll go round and lose to her at shells. Somebody will have to teach me the rules.",
            ),
            line(
                "",
                "Tane teaches her, all the way to the village. A girl is waiting there with a bowl of rice, and it has finally gone cold.",
            ),
        ],
        after: &[],
    },
    Step {
        id: "shrine_morning",
        chapter: CH3,
        place: "shrine_reimu",
        objective: Objective::Talk,
        goal: "Return to Reimu at the Hakurei Shrine for breakfast.",
        lines: &[
            line(
                "",
                "It is morning. The bowls are washed, and they stay washed.",
            ),
            line(
                "Reimu",
                "I called the card, and everybody went home. They left me one hat, two fairies and no money.",
            ),
            line(
                "Marisa",
                "I'm going, I'm going. I only came back for the hat.",
            ),
            line(
                "",
                "A newspaper lands on the veranda, still warm from the press. The front page shows a duel right here, with half the roof gone.",
            ),
            line(
                "Marisa",
                "Is that me, upside down in the donation box? That never happened.",
            ),
            line("Reimu", "No. It's dated tomorrow."),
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

    /// Where the step happens.
    pub fn at(&self) -> (&'static Zone, &'static Place) {
        find_place(self.place).expect("tested: every step names a place")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::{CHAPTERS, available_chapters};
    use crate::scenarios::all_scenarios;
    use std::collections::HashSet;

    #[test]
    fn steps_are_well_formed() {
        let mut ids = HashSet::new();
        for s in STEPS {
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

    #[test]
    fn progress_moves_one_step_at_a_time() {
        let mut finished: Option<&str> = None;
        for s in STEPS {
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
