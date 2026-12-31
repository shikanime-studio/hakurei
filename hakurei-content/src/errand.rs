//! What the people of Gensokyo ask of the players, a few small things each day
//! (docs/design/gdd.md, "Errands").

/// Something that somebody wants done.
#[derive(Debug, PartialEq, Eq)]
pub struct Errand {
    /// Saved with the players who did it, so it never changes.
    pub id: &'static str,
    /// The place of the person who asks.
    pub from: &'static str,
    pub task: Task,
    /// How they ask for it.
    pub words: &'static str,
    /// What is said when it is done, by whoever was waiting for it.
    pub thanks: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// Bring them so many of a material, by item id.
    Bring(&'static str, u32),
    /// Carry a message to the person at another place.
    Tell(&'static str),
}

impl Errand {
    /// How many offerings it brings. The materials take two won duels, which bring
    /// 20 themselves. A message takes only a walk.
    pub fn offerings(&self) -> u32 {
        match self.task {
            Task::Bring(..) => 25,
            Task::Tell(_) => 15,
        }
    }
}

/// How many errands there are on a day.
pub const ERRANDS_A_DAY: usize = 3;

const fn bring(
    id: &'static str,
    from: &'static str,
    (item, count): (&'static str, u32),
    words: &'static str,
    thanks: &'static str,
) -> Errand {
    Errand {
        id,
        from,
        task: Task::Bring(item, count),
        words,
        thanks,
    }
}

const fn tell(
    id: &'static str,
    from: &'static str,
    to: &'static str,
    words: &'static str,
    thanks: &'static str,
) -> Errand {
    Errand {
        id,
        from,
        task: Task::Tell(to),
        words,
        thanks,
    }
}

pub const ERRANDS: &[Errand] = &[
    bring(
        "reimu_tea",
        "shrine_reimu",
        ("mansion_tea", 3),
        "The tea is so thin that I can read through it. I'm not asking where you get more.",
        "Red tea. I'll drink it with my eyes closed. Thanks.",
    ),
    bring(
        "patchouli_mushrooms",
        "mansion_library",
        ("forest_mushroom", 3),
        "I need forest mushrooms for a potion. Marisa sells them to me, in exchange for my \
         own books.",
        "Fresh, and no book is missing. You may come again.",
    ),
    bring(
        "marisa_ice",
        "forest_marisa",
        ("lake_ice", 3),
        "My furnace gets a bit warm, y'know? Lake ice would do it. Quickly, maybe.",
        "Hear that? It stopped whistling! You're a lifesaver, and I mean that literally.",
    ),
    bring(
        "nitori_scrap",
        "mountain_nitori",
        ("mountain_scrap", 3),
        "Somebody won all my spare parts off my friends. Could you win a few of them back?",
        "That's the bolt! And that is... not mine, but I'll take it.",
    ),
    bring(
        "keine_bamboo",
        "village_school",
        ("green_bamboo", 3),
        "The children need new writing brushes, and the old ones have become swords.",
        "Good, straight bamboo. Today they will write, and tomorrow they will fence again.",
    ),
    bring(
        "satori_petals",
        "hell_satori",
        ("spirit_petal", 3),
        "My sister likes cherry petals. You wonder which sister. That is quite all right.",
        "You're welcome. Oh, you had not said it yet. Thank you, too.",
    ),
    bring(
        "sanae_salt",
        "mountain_moriya",
        ("spring_salt", 3),
        "We're opening a miracle bath at the shrine! It only lacks the miracle, and the salt.",
        "Wonderful! The first bath is free. The leaflet that comes with it is, too.",
    ),
    bring(
        "akyuu_lilies",
        "village_archive",
        ("spider_lily", 3),
        "I am describing the flowers of Muenzuka, and I have been told not to go there in \
         person.",
        "Six petals, curled back. I shall remember them, and who brought them.",
    ),
    bring(
        "alice_bamboo",
        "forest_alice",
        ("green_bamboo", 3),
        "The dolls want stilts. I did not teach them that word, so I'm curious.",
        "They have already fallen over twice. This is going very well.",
    ),
    tell(
        "mokou_to_keine",
        "bamboo_guide",
        "village_school",
        "Tell Keine that I'm coming to dinner. And that the fire last night was hardly \
         anything.",
        "\"Hardly anything\"? I'll cook something that is allowed to burn. Thank you.",
    ),
    tell(
        "aya_to_akyuu",
        "mountain_aya",
        "village_archive",
        "An early copy, for the archive! Run, before the news in it stops being true.",
        "Three mistakes on the first page. She is getting better. Thank you.",
    ),
    tell(
        "sanae_to_reimu",
        "mountain_moriya",
        "shrine_reimu",
        "Would you give this leaflet to Reimu? She closes the door when she sees me.",
        "Another leaflet. They do burn nicely. You can put it on the pile.",
    ),
    tell(
        "patchouli_to_marisa",
        "mansion_library",
        "forest_marisa",
        "Forty-one books are overdue. Here is the list. Read it to her slowly.",
        "Forty-one? I counted thirty-eight! Hey, now I know that I'm missing three.",
    ),
    tell(
        "parsee_to_alice",
        "hell_parsee",
        "forest_alice",
        "Tell the doll maker that her dolls are lovely. I hate it. Leave that part out.",
        "You left something out, didn't you? A compliment from her always has a second half.",
    ),
];

/// The errands of each day, by their ids. After the last day comes the first.
const DAYS: &[[&str; ERRANDS_A_DAY]] = &[
    ["reimu_tea", "patchouli_mushrooms", "mokou_to_keine"],
    ["marisa_ice", "nitori_scrap", "aya_to_akyuu"],
    ["keine_bamboo", "satori_petals", "patchouli_to_marisa"],
    ["sanae_salt", "akyuu_lilies", "parsee_to_alice"],
    ["alice_bamboo", "reimu_tea", "mokou_to_keine"],
    ["patchouli_mushrooms", "marisa_ice", "sanae_to_reimu"],
    ["nitori_scrap", "keine_bamboo", "parsee_to_alice"],
    ["satori_petals", "sanae_salt", "aya_to_akyuu"],
    ["akyuu_lilies", "alice_bamboo", "patchouli_to_marisa"],
];

pub fn find_errand(id: &str) -> Option<&'static Errand> {
    ERRANDS.iter().find(|errand| errand.id == id)
}

/// The errands of a day, counted from any day.
pub fn errands_on(day: i64) -> impl Iterator<Item = &'static Errand> {
    let today = &DAYS[day.rem_euclid(DAYS.len() as i64) as usize];
    today.iter().filter_map(|id| find_errand(id))
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use super::*;
    use crate::{ITEMS, ItemKind, PlaceKind, find_item, find_place};

    #[test]
    fn every_errand_is_for_somebody_who_is_there() {
        let person = |id: &str| find_place(id).unwrap().1.kind == PlaceKind::Person;
        for errand in ERRANDS {
            assert_eq!(find_errand(errand.id), Some(errand), "ids are unique");
            assert!(person(errand.from), "{}", errand.id);
            match errand.task {
                Task::Tell(to) => assert!(person(to) && to != errand.from, "{}", errand.id),
                Task::Bring(item, count) => {
                    assert_eq!(find_item(item).unwrap().kind, ItemKind::Material);
                    assert!(count > 0);
                }
            }
        }
    }

    #[test]
    fn everybody_has_one_thing_to_say_a_day() {
        for day in 0..DAYS.len() as i64 {
            let today: Vec<_> = errands_on(day).collect();
            assert_eq!(today.len(), ERRANDS_A_DAY, "day {day}");
            let places = today.iter().flat_map(|errand| match errand.task {
                Task::Bring(..) => vec![errand.from],
                Task::Tell(to) => vec![errand.from, to],
            });
            let places: Vec<_> = places.collect();
            let different: HashSet<_> = places.iter().collect();
            assert_eq!(different.len(), places.len(), "day {day}");
            let tomorrow: Vec<_> = errands_on(day + 1).collect();
            assert!(today.iter().all(|e| !tomorrow.contains(e)), "day {day}");
        }
    }

    #[test]
    fn nothing_is_left_out() {
        let days = DAYS.len() as i64;
        let asked: HashSet<_> = (0..days).flat_map(errands_on).map(|e| e.id).collect();
        assert_eq!(asked.len(), ERRANDS.len());
        let wanted = ERRANDS.iter().filter_map(|errand| match errand.task {
            Task::Bring(item, _) => Some(item),
            Task::Tell(_) => None,
        });
        let materials = ITEMS.iter().filter(|i| i.kind == ItemKind::Material);
        assert_eq!(
            wanted.collect::<BTreeSet<_>>(),
            materials.map(|item| item.id).collect()
        );
    }

    #[test]
    fn days_before_the_first_have_errands_too() {
        assert_eq!(errands_on(-1).next(), errands_on(8).next());
        assert_eq!(errands_on(9).next(), errands_on(0).next());
    }
}
