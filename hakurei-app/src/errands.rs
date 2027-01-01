//! What the people of Gensokyo ask of the player today: the list on the world
//! screen, and what is left to do at a place.

use std::collections::HashMap;

use hakurei_client::world::{Bag, ErrandView, Errands};
use hakurei_content::{Errand, Place, Task, find_errand, find_item, find_place, find_zone};
use hakurei_core::world::Coord;

/// The errands of today, and what the player carries for them.
#[derive(Default)]
pub struct ErrandBoard {
    today: Vec<(&'static Errand, ErrandView)>,
    bag: HashMap<String, u32>,
    /// Switched off by the server.
    pub off: bool,
}

/// What the player can do about an errand where they stand.
#[derive(Debug, PartialEq, Eq)]
pub struct Offer {
    pub errand: &'static Errand,
    /// What the person at the place says.
    pub words: &'static str,
    /// What the button does, or what is still missing.
    pub action: Result<&'static str, String>,
}

/// One line of the list.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    pub done: bool,
    /// Where it goes on.
    pub place: &'static str,
}

fn name(place: &str) -> &'static str {
    find_place(place).map_or("somebody", |(_, place)| place.name)
}

fn item_name(item: &'static str) -> &'static str {
    find_item(item).map_or(item, |item| item.name)
}

impl ErrandBoard {
    /// Take the errands from the server. Returns what the player hears about
    /// those that went on.
    pub fn set(&mut self, errands: &Errands) -> Vec<String> {
        // Whatever this program does not know is left out.
        let known = |view: &ErrandView| Some((find_errand(&view.errand)?, view.clone()));
        let today: Vec<_> = errands.errands.iter().filter_map(known).collect();
        let before = std::mem::replace(&mut self.today, today);
        let mut news = Vec::new();
        for (errand, now) in &self.today {
            let Some((_, was)) = before.iter().find(|(e, _)| e == errand) else {
                continue;
            };
            let waiting = match errand.task {
                Task::Bring(..) => errand.from,
                Task::Tell(to) => to,
            };
            if now.done && !was.done {
                news.push(format!("{}: {}", name(waiting), errand.thanks));
            } else if now.taken && !was.taken {
                let from = name(errand.from);
                news.push(format!(
                    "You carry a message from {from} to {}.",
                    name(waiting)
                ));
            }
        }
        news
    }

    pub fn set_bag(&mut self, bag: &Bag) {
        let items = bag.items.iter();
        self.bag = items.map(|s| (s.item.clone(), s.count)).collect();
    }

    fn carried(&self, item: &str) -> u32 {
        self.bag.get(item).copied().unwrap_or(0)
    }

    fn open(&self) -> impl Iterator<Item = &(&'static Errand, ErrandView)> {
        self.today
            .iter()
            .filter(|(_, view)| !self.off && !view.done)
    }

    /// What somebody at this place wants from the player.
    pub fn offer(&self, place: &Place) -> Option<Offer> {
        self.open().find_map(|(errand, view)| {
            let (words, action) = match errand.task {
                Task::Bring(item, count) if errand.from == place.id => {
                    let has = self.carried(item);
                    let missing = || {
                        let found = find_item(item).and_then(|item| find_zone(item.zone));
                        let found = found.map_or("", |zone| zone.name);
                        let item = item_name(item);
                        format!(
                            "You have {has} of {count}: {item}. Won duels bring it here: {found}."
                        )
                    };
                    let action = (has >= count).then_some("Hand over").ok_or_else(missing);
                    (errand.words, action)
                }
                Task::Tell(_) if errand.from == place.id && !view.taken => {
                    (errand.words, Ok("Take the message"))
                }
                Task::Tell(to) if to == place.id && view.taken => {
                    (place.about, Ok("Give the message"))
                }
                _ => return None,
            };
            Some(Offer {
                errand,
                words,
                action,
            })
        })
    }

    /// Where the open errands go on, for the map.
    pub fn marks(&self) -> Vec<Coord> {
        let entries = self.entries().into_iter().filter(|entry| !entry.done);
        let place = |entry: Entry| find_place(entry.place);
        let places = entries.filter_map(place);
        places.map(|(zone, place)| zone.cell(place.pos)).collect()
    }

    /// The list, empty if nobody asks for anything.
    pub fn entries(&self) -> Vec<Entry> {
        let today = self.today.iter().filter(|_| !self.off);
        let entry = |(errand, view): &(&'static Errand, ErrandView)| {
            let (text, place) = match errand.task {
                Task::Bring(item, count) => {
                    let has = match view.done {
                        true => count,
                        false => self.carried(item).min(count),
                    };
                    let (item, who) = (item_name(item), name(errand.from));
                    (format!("{who}: {item} {has}/{count}"), errand.from)
                }
                Task::Tell(to) => {
                    let text = format!("{}: a message for {}", name(errand.from), name(to));
                    (text, if view.taken { to } else { errand.from })
                }
            };
            Entry {
                text,
                done: view.done,
                place,
            }
        };
        today.map(entry).collect()
    }
}

#[cfg(test)]
mod tests {
    use hakurei_client::world::Stack;

    use super::*;

    fn view(errand: &str, taken: bool, done: bool) -> ErrandView {
        ErrandView {
            errand: errand.into(),
            taken,
            done,
        }
    }

    fn board(errands: Vec<ErrandView>) -> ErrandBoard {
        let mut board = ErrandBoard::default();
        let news = board.set(&Errands {
            errands,
            seconds_left: 60,
        });
        assert!(news.is_empty(), "nothing has happened yet");
        board
    }

    fn at(place: &str) -> &'static Place {
        find_place(place).unwrap().1
    }

    #[test]
    fn a_material_is_handed_over_when_there_is_enough() {
        let mut board = board(vec![view("reimu_tea", false, false)]);
        assert_eq!(board.offer(at("forest_marisa")), None);
        let missing = board.offer(at("shrine_reimu")).unwrap().action;
        assert_eq!(
            missing,
            Err(
                "You have 0 of 3: Mansion tea. Won duels bring it here: Scarlet Devil Mansion."
                    .into()
            )
        );
        board.set_bag(&Bag {
            items: vec![Stack {
                item: "mansion_tea".into(),
                count: 5,
            }],
        });
        let offer = board.offer(at("shrine_reimu")).unwrap();
        assert_eq!(offer.action, Ok("Hand over"));
        assert_eq!(board.entries()[0].text, "Reimu Hakurei: Mansion tea 3/3");
        let news = board.set(&Errands {
            errands: vec![view("reimu_tea", false, true)],
            seconds_left: 60,
        });
        assert!(news[0].starts_with("Reimu Hakurei: Red tea."), "{news:?}");
        assert_eq!(board.offer(at("shrine_reimu")), None);
        assert!(board.marks().is_empty());
    }

    #[test]
    fn a_message_goes_from_one_to_the_other() {
        let id = "mokou_to_keine";
        let mut board = board(vec![view(id, false, false), view("unknown", false, false)]);
        assert_eq!(board.entries().len(), 1);
        assert_eq!(board.entries()[0].place, "bamboo_guide");
        let offer = board.offer(at("bamboo_guide")).unwrap();
        assert_eq!(offer.action, Ok("Take the message"));
        assert_eq!(board.offer(at("village_school")), None);
        let news = board.set(&Errands {
            errands: vec![view(id, true, false)],
            seconds_left: 60,
        });
        assert_eq!(
            news,
            ["You carry a message from Fujiwara no Mokou to Keine Kamishirasawa."]
        );
        assert_eq!(board.offer(at("bamboo_guide")), None);
        assert_eq!(board.entries()[0].place, "village_school");
        let offer = board.offer(at("village_school")).unwrap();
        assert_eq!(offer.action, Ok("Give the message"));
    }

    #[test]
    fn nobody_asks_while_errands_are_off() {
        let mut board = board(vec![view("reimu_tea", false, false)]);
        board.off = true;
        assert!(board.entries().is_empty() && board.marks().is_empty());
        assert_eq!(board.offer(at("shrine_reimu")), None);
    }
}
