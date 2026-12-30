//! All content of the game: what this crate defines, and the packs on top.
//!
//! The rest of the program asks here and cannot tell the two apart. Packs are
//! read once, when somebody first asks. A pack that is wrong is refused with all
//! others, since a server without a chapter would look like a working one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hakurei_core::world::Spellcard;
use hakurei_core::world::character::ClassId;
use hakurei_core::world::scenario::Scenario;
use sha2::{Digest, Sha256};

use crate::campaign::Chapter;
use crate::pack::{Character, Duel, Ground, Pack, Placed, keep, keep_all};
use crate::story::{Objective, Step};
use crate::zones::{Place, PlaceKind, Terrain, ZONES, Zone};

/// Everything there is in Gensokyo.
pub struct Catalog {
    pub(crate) zones: Vec<Zone>,
    pub(crate) chapters: Vec<Chapter>,
    pub(crate) steps: Vec<Step>,
    characters: BTreeMap<ClassId, Character>,
    duels: Vec<Duel>,
    figures: BTreeMap<&'static str, &'static str>,
    scripts: BTreeMap<String, &'static [u8]>,
    /// Ids of duels and story steps that came with a pack.
    packed: BTreeSet<&'static str>,
    folders: Vec<PathBuf>,
    version: String,
}

/// A chapter from a pack, on its way into the story.
struct Told {
    pack: String,
    after: Option<String>,
    chapter: Chapter,
    steps: Vec<Step>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

/// Where the packs are: `HAKUREI_PACKS`, or else the folder `content/packs`
/// beside the program, where the launcher puts them. A program that cargo built
/// finds the ones in the repository.
pub fn packs_folder() -> PathBuf {
    if let Some(folder) = std::env::var_os("HAKUREI_PACKS") {
        return folder.into();
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("content/packs")))
        .filter(|folder| folder.is_dir());
    beside.unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../packs").into())
}

/// Read the packs now, and say what is wrong with them. Programs call it as they
/// start; without it, the first question reads them and panics if they are wrong.
pub fn load() -> Result<&'static Catalog, String> {
    if let Some(catalog) = CATALOG.get() {
        return Ok(catalog);
    }
    let catalog = Catalog::read(&packs_folder())?;
    Ok(CATALOG.get_or_init(|| catalog))
}

/// Go on without packs. A client does when its own are damaged: the player still
/// has a game, and hears that it differs from the server's.
pub fn load_without_packs() {
    CATALOG.get_or_init(|| Catalog::join(Vec::new()).expect("tested: the game stands alone"));
}

pub fn catalog() -> &'static Catalog {
    load().unwrap_or_else(|e| panic!("content packs: {e}"))
}

impl Catalog {
    /// Read every pack in `folder`, in the order of their names.
    pub fn read(folder: &Path) -> Result<Self, String> {
        let listed = std::fs::read_dir(folder);
        let listed = listed.map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut paths = Vec::new();
        for entry in listed {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.join("pack.toml").is_file() {
                paths.push(path);
            }
        }
        paths.sort();
        let mut packs = Vec::new();
        for path in &paths {
            packs.push(Pack::read(path).map_err(|e| format!("{}: {e}", path.display()))?);
        }
        let mut catalog = Self::join(packs)?;
        catalog.folders = paths;
        Ok(catalog)
    }

    /// Put the packs on top of the content of this crate.
    fn join(packs: Vec<Pack>) -> Result<Self, String> {
        let mut all = Self {
            zones: ZONES.to_vec(),
            chapters: Vec::new(),
            steps: Vec::new(),
            characters: BTreeMap::new(),
            duels: Vec::new(),
            figures: BTreeMap::new(),
            scripts: BTreeMap::new(),
            packed: BTreeSet::new(),
            folders: Vec::new(),
            version: String::new(),
        };
        let mut digest = Sha256::new();
        let mut chapters = Vec::new();
        for mut pack in packs {
            if let Some((after, chapter)) = pack.chapter.take() {
                chapters.push(Told {
                    pack: pack.id.clone(),
                    after,
                    chapter,
                    steps: std::mem::take(&mut pack.steps),
                });
            }
            digest.update(pack.id.as_bytes());
            digest.update(pack.digest);
            let id = pack.id.clone();
            all.add(pack).map_err(|e| format!("{id}: {e}"))?;
        }
        all.tell(chapters)?;
        all.version = digest.finalize()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        all.check()?;
        Ok(all)
    }

    fn add(&mut self, pack: Pack) -> Result<(), String> {
        for character in pack.characters {
            let class = character.class;
            let built_in = !crate::built_in_kit(class).spellcards.is_empty();
            if built_in || self.characters.contains_key(&class) {
                return Err(format!("{}: class {class} is taken", character.name));
            }
            self.characters.insert(class, character);
        }
        for ground in &pack.grounds {
            self.lay(ground)?;
        }
        self.settle(pack.places)?;
        self.packed.extend(pack.duels.iter().map(|d| d.id));
        self.duels.extend(pack.duels);
        self.scripts.extend(pack.scripts);
        Ok(())
    }

    /// Put the chapters in order, whatever the order of the packs is.
    fn tell(&mut self, mut chapters: Vec<Told>) -> Result<(), String> {
        while !chapters.is_empty() {
            let known = |after: &str| self.chapters.iter().position(|c| c.id == after);
            let next = chapters.iter().enumerate().find_map(|(i, told)| {
                let at = match &told.after {
                    None => 0,
                    Some(after) => known(after)? + 1,
                };
                Some((i, at))
            });
            let Some((next, at)) = next else {
                // Name the one that nobody brings, not those that wait for it.
                let lost = |told: &&Told| {
                    let after = told.after.as_deref();
                    chapters.iter().all(|c| Some(c.chapter.id) != after)
                };
                let Told { pack, after, .. } = chapters.iter().find(lost).unwrap_or(&chapters[0]);
                let after = after.as_deref().unwrap_or_default();
                return Err(format!(
                    "{pack}: there is no chapter {after:?} before its own"
                ));
            };
            let told = chapters.remove(next);
            let start = match &told.after {
                None if !self.chapters.is_empty() => {
                    return Err(format!(
                        "{}: the story has a first chapter, so this one needs `after`",
                        told.pack
                    ));
                }
                None => 0,
                // Its steps come after all of that chapter's.
                Some(after) => {
                    let end = self.steps.iter().rposition(|s| s.chapter == after);
                    end.map_or(self.steps.len(), |i| i + 1)
                }
            };
            self.chapters.insert(at, told.chapter);
            self.packed.extend(told.steps.iter().map(|s| s.id));
            self.steps.splice(start..start, told.steps);
        }
        Ok(())
    }

    fn zone_mut(&mut self, id: &str) -> Result<&mut Zone, String> {
        let zone = self.zones.iter_mut().find(|z| z.id == id);
        zone.ok_or_else(|| format!("there is no zone {id:?}"))
    }

    /// Lay the rows of a pack over the ground of a zone.
    fn lay(&mut self, over: &Ground) -> Result<(), String> {
        let zone = self.zone_mut(&over.zone)?;
        let mut rows: Vec<Vec<u8>> = zone.ground.iter().map(|r| r.as_bytes().into()).collect();
        for (y, row) in over.rows.iter().enumerate() {
            for (x, symbol) in row.bytes().enumerate().filter(|(_, s)| *s != b' ') {
                let cell = rows.get_mut(over.at.1 + y);
                let cell = cell.and_then(|row| row.get_mut(over.at.0 + x));
                let cell = cell.ok_or_else(|| format!("ground beyond {}", over.zone))?;
                if Terrain::from_symbol(symbol).is_none() {
                    return Err(format!("{}: unknown ground {row:?}", over.zone));
                }
                *cell = symbol;
            }
        }
        let row = |bytes| keep(String::from_utf8(bytes).expect("symbols are ASCII"));
        zone.ground = keep_all(rows.into_iter().map(row).collect());
        Ok(())
    }

    fn settle(&mut self, places: Vec<Placed>) -> Result<(), String> {
        for placed in places {
            let zone = self.zone_mut(&placed.zone)?;
            let mut all = zone.places.to_vec();
            all.push(placed.place);
            zone.places = keep_all(all);
            if let Some(figure) = placed.figure {
                self.figures.insert(placed.place.id, figure);
            }
        }
        Ok(())
    }

    /// Find what would only fail once a player got there.
    fn check(&self) -> Result<(), String> {
        let places = || self.zones.iter().flat_map(|z| z.places.iter());
        let mut ids = BTreeSet::new();
        for place in places() {
            if !ids.insert(place.id) {
                return Err(format!("two places have the id {:?}", place.id));
            }
        }
        for zone in &self.zones {
            check_ground(zone)?;
        }

        let scenarios = self.scenarios();
        // Duels between players have a name too.
        let mut names = BTreeSet::from([crate::SPARRING]);
        for scenario in &scenarios {
            if !names.insert(scenario.name) {
                return Err(format!("two duels have the id {:?}", scenario.name));
            }
            scenario.build()?;
        }
        for place in places() {
            if let PlaceKind::Encounter { scenario } = place.kind
                && !names.contains(scenario)
            {
                return Err(format!("{}: there is no duel {scenario:?}", place.id));
            }
        }
        for character in self.characters.values() {
            check_character(character)?;
        }

        let mut ids = BTreeSet::new();
        for chapter in &self.chapters {
            if !ids.insert(chapter.id) {
                return Err(format!("two chapters have the id {:?}", chapter.id));
            }
            if !names.contains(chapter.boss_encounter) {
                let boss = chapter.boss_encounter;
                return Err(format!("{}: there is no duel {boss:?}", chapter.id));
            }
        }
        let mut ids = BTreeSet::new();
        for step in &self.steps {
            if !ids.insert(step.id) {
                return Err(format!("two story steps have the id {:?}", step.id));
            }
            self.check_step(step, &names)
                .map_err(|e| format!("story step {}: {e}", step.id))?;
        }
        Ok(())
    }

    fn check_step(&self, step: &Step, duels: &BTreeSet<&str>) -> Result<(), String> {
        let chapter = self.chapters.iter().find(|c| c.id == step.chapter);
        let chapter = chapter.ok_or("its chapter does not exist")?;
        let here = |z: &&Zone| z.places.iter().any(|p| p.id == step.place);
        let zone = self.zones.iter().find(here);
        let zone = zone.ok_or_else(|| format!("there is no place {:?}", step.place))?;
        if !chapter.zone_path.contains(&zone.id) {
            return Err(format!("the chapter does not go to {}", zone.id));
        }
        if step.goal.is_empty() || step.lines.is_empty() {
            return Err("it needs a goal and lines".into());
        }
        match step.objective {
            Objective::Win(duel) if !duels.contains(duel) => {
                Err(format!("there is no duel {duel:?}"))
            }
            Objective::Win(_) if step.after.is_empty() => {
                Err("nobody says anything after the duel".into())
            }
            Objective::Talk if !step.after.is_empty() => {
                Err("`after` is said after a duel, and there is none".into())
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn scenarios(&self) -> Vec<Scenario> {
        let mut all = crate::scenarios::built_in();
        all.extend(self.duels.iter().map(|duel| {
            let foes: Vec<_> = duel.foes.iter().map(|f| (f.class, f.at, f.hp)).collect();
            crate::scenarios::duel(duel.id, duel.about, duel.size, duel.party, duel.side, &foes)
        }));
        all
    }

    /// Someone from a pack.
    pub fn character(&self, class: ClassId) -> Option<&Character> {
        self.characters.get(&class)
    }

    pub fn characters(&self) -> impl Iterator<Item = &Character> {
        self.characters.values()
    }

    /// A duel from a pack.
    pub fn duel(&self, id: &str) -> Option<&Duel> {
        self.duels.iter().find(|d| d.id == id)
    }

    /// The scripts of a duel, by the class that follows each.
    pub(crate) fn scripts_in(
        &self,
        duel: &str,
    ) -> impl Iterator<Item = (ClassId, &(String, Vec<Spellcard>))> {
        let foes = self.duel(duel).into_iter().flat_map(|d| &d.foes);
        foes.filter_map(|foe| Some((foe.class, foe.script.as_ref()?)))
    }

    /// The WebAssembly module of each script, by `pack/script`.
    pub fn scripts(&self) -> &BTreeMap<String, &'static [u8]> {
        &self.scripts
    }

    /// Whose picture stands at a place from a pack.
    pub fn figure_at(&self, place: &Place) -> Option<&'static str> {
        self.figures.get(place.id).copied()
    }

    /// Whether a duel or a story step came with a pack.
    pub fn is_packed(&self, id: &str) -> bool {
        self.packed.contains(id)
    }

    /// The folder of each pack, for their pictures.
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    /// The same for two programs whose packs have the same rules and story.
    /// Pictures don't count.
    pub fn version(&self) -> &str {
        &self.version
    }
}

fn check_ground(zone: &Zone) -> Result<(), String> {
    let marks = zone.ground.iter().flat_map(|row| row.bytes());
    let marks = marks.filter(|s| *s == b'o').count();
    let marked = |p: &Place| zone.ground_at(zone.cell(p.pos)) == Some(Terrain::Place);
    if let Some(place) = zone.places.iter().find(|p| !marked(p)) {
        return Err(format!("{}: no `o` in the ground marks it", place.id));
    }
    if marks != zone.places.len() {
        return Err(format!("{}: an `o` in the ground has no place", zone.id));
    }
    Ok(())
}

fn check_character(character: &Character) -> Result<(), String> {
    let name = character.name;
    let ap = character.kit.budgets.0;
    let hands = character.phases.iter().map(|(_, hand)| hand);
    for hand in hands.chain([&character.kit.spellcards]) {
        if hand.is_empty() {
            return Err(format!("{name} has an empty hand"));
        }
        if let Some(card) = hand.iter().find(|c| c.ap_cost > ap) {
            return Err(format!("{name} can never pay for {:?}", card.name));
        }
    }
    let whole: u32 = character.kit.spellcards.iter().map(|c| c.ap_cost).sum();
    if whole <= ap {
        return Err(format!("{name} can cast the whole hand in one turn"));
    }
    let shares = character.phases.iter().map(|(hp, _)| *hp);
    if !shares.clone().all(|hp| (1..100).contains(&hp)) || !shares.is_sorted_by(|a, b| a > b) {
        return Err(format!("{name}: `hp` of the phases must fall, below 100"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ZONE_SHRINE, find_place};

    fn shipped() -> PathBuf {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../packs").into()
    }

    /// A folder with the shipped packs, changed by `change`.
    fn changed(test: &str, change: impl Fn(&Path)) -> Result<Catalog, String> {
        let name = format!("hakurei-packs-{test}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        for file in [
            "eientei/pack.toml",
            "eientei/characters.toml",
            "eientei/duels.toml",
            "eientei/places.toml",
            "eientei/story.toml",
            "eientei/scripts/night.wasm",
            "mansion/pack.toml",
            "mansion/characters.toml",
            "mansion/duels.toml",
            "mansion/places.toml",
            "mansion/story.toml",
            "netherworld/pack.toml",
            "netherworld/characters.toml",
            "netherworld/duels.toml",
            "netherworld/places.toml",
            "netherworld/story.toml",
        ] {
            let to = folder.join(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(shipped().join(file), to).unwrap();
        }
        let pack = folder.join("eientei");
        change(&pack);
        let read = Catalog::read(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        read
    }

    fn replaced(test: &str, file: &str, old: &str, new: &str) -> String {
        let read = changed(test, |pack| {
            let text = std::fs::read_to_string(pack.join(file)).unwrap();
            assert!(text.contains(old), "{old}");
            std::fs::write(pack.join(file), text.replacen(old, new, 1)).unwrap();
        });
        read.err().expect("the pack is refused")
    }

    #[test]
    fn the_game_stands_without_packs() {
        let alone = Catalog::join(Vec::new()).unwrap();
        let whole = Catalog::read(&shipped()).unwrap();
        assert!(alone.chapters.is_empty() && alone.steps.is_empty());
        assert!(alone.scenarios().iter().all(|s| s.name != "eientei_moon"));
        assert!(alone.zones.iter().any(|z| z.id == ZONE_SHRINE));
        assert_ne!(alone.version(), whole.version());
    }

    #[test]
    fn chapters_follow_each_other_whatever_the_folders_are_called() {
        let whole = Catalog::read(&shipped()).unwrap();
        let order: Vec<_> = whole.chapters.iter().map(|c| c.id).collect();
        assert_eq!(order, ["ch1_th06", "ch2_th07", "ch3_th08"]);
        let gone = changed("gone", |pack| {
            std::fs::remove_dir_all(pack.with_file_name("mansion")).unwrap();
        });
        let error = gone.err().expect("chapter 2 needs chapter 1");
        assert!(error.contains("no chapter \"ch1_th06\""), "{error}");
        let error = replaced("first", "story.toml", "after = \"ch2_th07\"\n", "");
        assert!(error.contains("needs `after`"), "{error}");
    }

    #[test]
    fn eientei_is_a_pack() {
        let eientei = ["bamboo_fire", "eientei_gate", "eientei_moon", "night_feast"];
        assert!(eientei.iter().all(|id| catalog().is_packed(id)));
        assert!(!catalog().is_packed("bamboo_forest"));
        let (zone, gate) = find_place("eientei_gate").unwrap();
        assert_eq!(zone.id, "bamboo_forest");
        assert_eq!(catalog().figure_at(gate), Some("reisen"));
        assert!(catalog().scripts().contains_key("eientei/night"));
    }

    #[test]
    fn the_version_follows_the_rules_and_not_the_pictures() {
        let same = changed("same", |pack| {
            std::fs::create_dir(pack.join("people")).unwrap();
            std::fs::write(pack.join("people/reisen.png"), "new").unwrap();
        });
        let shipped = Catalog::read(&shipped()).unwrap();
        assert_eq!(same.unwrap().version(), shipped.version());
        let other = changed("other", |pack| {
            let file = pack.join("duels.toml");
            let text = std::fs::read_to_string(&file).unwrap();
            std::fs::write(file, text.replace("hp = 190", "hp = 191")).unwrap();
        });
        assert_ne!(other.unwrap().version(), shipped.version());
    }

    #[test]
    fn a_wrong_pack_is_refused_with_the_reason() {
        for (n, (file, old, new, why)) in [
            ("pack.toml", "format = 1", "format = 2", "reads format 1"),
            (
                "characters.toml",
                "class = 12",
                "class = 7",
                "class 7 is taken",
            ),
            (
                "characters.toml",
                "rest = 2",
                "rset = 2",
                "unknown field `rset`",
            ),
            (
                "characters.toml",
                "\"Smoulder\", \"Elbow",
                "\"Smolder\", \"Elbow",
                "no card \"Smolder\"",
            ),
            ("characters.toml", "ap = 8", "ap = 3", "can never pay"),
            ("characters.toml", "ap = 8", "ap = 80", "whole hand"),
            ("characters.toml", "hp = 50", "hp = 100", "must fall"),
            (
                "duels.toml",
                "who = \"Mokou\"",
                "who = \"Rumia\"",
                "who is \"Rumia\"?",
            ),
            ("duels.toml", "at = [8, 4]", "at = [80, 4]", "out of bounds"),
            (
                "duels.toml",
                "name = \"night\"",
                "name = \"../night\"",
                "no name for a script",
            ),
            (
                "places.toml",
                "at = [11, 8]",
                "at = [12, 8]",
                "no `o` in the ground",
            ),
            (
                "places.toml",
                "\" o      \"",
                "\" o  x   \"",
                "unknown ground",
            ),
            (
                "places.toml",
                "at = [10, 8]",
                "at = [12, 8]",
                "ground beyond",
            ),
            (
                "story.toml",
                "after = \"ch2_th07\"",
                "after = \"ch9\"",
                "no chapter \"ch9\"",
            ),
            (
                "story.toml",
                "win = \"eientei_gate\"",
                "win = \"gate\"",
                "no duel \"gate\"",
            ),
            (
                "story.toml",
                "place = \"shrine_reimu\"",
                "place = \"lake_shore\"",
                "does not go to misty_lake",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let error = replaced(&format!("wrong{n}"), file, old, new);
            assert!(error.contains(why), "{new}: {error}");
        }
    }
}
