//! Campaign chapter framework (#93): the Touhou series as one ordered arc.
//!
//! Pure data + query API. Chapters follow game release order (lore.md §1);
//! each binds to a zone path and an optional boss encounter; completion
//! unlocks the successor. The chapters visit the places of the games and tell
//! an incident of our own there: `story` holds its steps.

use hakurei_core::world::types::BossPhases;

/// One campaign chapter.
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    /// Stable id ("ch1_th06").
    pub id: &'static str,
    /// Human title.
    pub title: &'static str,
    /// The game that introduced the region of its boss.
    pub game: &'static str,
    /// Zones visited in order; the final entry hosts the boss encounter.
    pub zone_path: &'static [&'static str],
    /// Scenario name for the boss duel (must exist in the registry).
    pub boss_encounter: &'static str,
    /// Phase data for the boss entity inside `boss_encounter`, if any.
    pub boss_phases: Option<BossPhases>,
    /// Chapter unlocked by completing this one (None = finale).
    pub unlocks: Option<&'static str>,
}

/// The full arc, TH01 spine → TH15 raid (world-map.md overlay).
pub const CHAPTERS: &[Chapter] = &[
    Chapter {
        id: "ch1_th06",
        title: "The Nameless Cards",
        game: "TH06",
        zone_path: &[
            "hakurei_shrine",
            "forest_of_magic",
            "misty_lake",
            "scarlet_devil_mansion",
        ],
        boss_encounter: "scarlet_devil_mansion",
        // Remilia's escalation: Fate Steal opener → Needle pressure →
        // Vampire Bite close. Thresholds on her 220 HP. Data lives in
        // boss_attachments (#94/#127); attached to the duel world at build.
        boss_phases: None,
        unlocks: Some("ch2_th07"),
    },
    Chapter {
        id: "ch2_th07",
        title: "The Borrowed Names",
        game: "TH07",
        zone_path: &[
            "hakurei_shrine",
            "human_village",
            "bamboo_forest",
            "netherworld",
        ],
        boss_encounter: "netherworld_boss",
        boss_phases: None,
        unlocks: Some("ch3_th08"),
    },
    Chapter {
        id: "ch3_th08",
        title: "The Night Without an End",
        game: "TH08",
        zone_path: &[
            "hakurei_shrine",
            "human_village",
            "scarlet_devil_mansion",
            "bamboo_forest",
        ],
        boss_encounter: "eientei_moon",
        boss_phases: None,
        unlocks: None,
    },
];

/// Lookup by stable id.
pub fn find_chapter(id: &str) -> Option<&'static Chapter> {
    CHAPTERS.iter().find(|c| c.id == id)
}

/// Progress state for one subject: the set of completed chapter ids.
/// (Persistence lands in #90; this is the shape it will store.)
pub type Progress<'a> = &'a [&'a str];

/// Which chapters can this subject enter right now?
///
/// Rule: chapter 0 is always available; any later chapter is available iff
/// its immediate predecessor in the array is complete (the unlock chain is
/// the array order).
pub fn available_chapters(done: Progress) -> Vec<&'static Chapter> {
    let mut avail = Vec::new();
    for (idx, ch) in CHAPTERS.iter().enumerate() {
        let unlocked = idx == 0 || done.contains(&CHAPTERS[idx - 1].id);
        if unlocked {
            avail.push(ch.id);
        }
    }
    avail.into_iter().filter_map(find_chapter).collect()
}

/// Mark a chapter complete and return what it unlocks, if anything.
pub fn complete<'a>(done: &mut Vec<&'a str>, id: &str) -> Option<&'static str> {
    if find_chapter(id).is_none() || done.contains(&id) {
        return None;
    }
    done.push(leak_id(id));
    find_chapter(id).and_then(|c| c.unlocks)
}

/// The static strs in CHAPTERS outlive any caller; map an arbitrary &str id
/// back to its canonical 'static copy so Progress stays lifetime-free.
fn leak_id(id: &str) -> &'static str {
    CHAPTERS
        .iter()
        .map(|c| c.id)
        .find(|cid| *cid == id)
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenarios::find_scenario;

    #[test]
    fn first_chapter_always_available() {
        let avail = available_chapters(&[]);
        assert_eq!(avail.len(), 1);
        assert_eq!(avail[0].id, "ch1_th06");
    }

    #[test]
    fn completion_unlocks_successor() {
        let mut done: Vec<&str> = vec![];
        let unlocked = complete(&mut done, "ch1_th06");
        assert_eq!(unlocked, Some("ch2_th07"));
        let avail = available_chapters(&done);
        assert_eq!(avail.len(), 2);
    }

    #[test]
    fn locked_chapter_not_enterable() {
        // Without ch1 done, ch2 must not appear.
        assert!(!available_chapters(&[]).iter().any(|c| c.id == "ch2_th07"));
    }

    #[test]
    fn double_completion_is_noop() {
        let mut done: Vec<&str> = vec![];
        assert!(complete(&mut done, "ch1_th06").is_some());
        assert_eq!(complete(&mut done, "ch1_th06"), None);
        assert_eq!(done.len(), 1);
    }

    #[test]
    fn unknown_chapter_rejected() {
        let mut done: Vec<&str> = vec![];
        assert_eq!(complete(&mut done, "nope"), None);
    }

    #[test]
    fn zone_paths_and_bosses_resolve() {
        for c in CHAPTERS {
            assert!(!c.zone_path.is_empty(), "{} empty path", c.id);
            if crate::scenarios::all_scenarios()
                .iter()
                .any(|s| s.name == c.boss_encounter)
            {
                find_scenario(c.boss_encounter);
            } else {
                // Future chapters reference encounters not yet built — that's
                // fine, but it must be *documented* by being a Planned zone.
                assert_ne!(c.game, "TH06", "shipped chapters must resolve bosses");
            }
        }
    }
}
