//! Content packs: folders of data files that add characters, duels, places and
//! a chapter of the story to the game (ADR-0020, docs/content-packs.md).
//!
//! This module reads one folder. `catalog` joins the packs with the content of
//! this crate, and checks the whole.

use std::collections::BTreeMap;
use std::path::Path;

use hakurei_core::world::character::{ClassId, SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use hakurei_core::world::types::{BossPhases, Counter, KitSpec};
use hakurei_core::world::{
    CIRNO, FACTION_MOUNTAIN, FACTION_SDM, FACTION_UNALIGNED, FactionId, REMILIA,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::boss_attachments::{card, declared};
use crate::campaign::Chapter;
use crate::residents::{KOMACHI, MOMIJI, NITORI, PARSEE, YUUGI};
use crate::story::{Line, Objective, Step};
use crate::zones::{Place, PlaceKind};

/// The version of the format that this game reads.
const FORMAT: u32 = 1;

/// Someone whom a pack brings into the duels.
#[derive(Debug, Clone, PartialEq)]
pub struct Character {
    pub class: ClassId,
    pub name: &'static str,
    /// Their pictures, by file name.
    pub figure: &'static str,
    /// The shape and colour of their bullets, which only clients know.
    pub bullet: &'static str,
    pub color: u32,
    pub kit: KitSpec,
    /// Hands that replace the first one, each with the share of HP in percent
    /// at which it does.
    pub phases: Vec<(u32, Vec<Spellcard>)>,
    pub counter: Option<Counter>,
}

impl Character {
    /// Their later hands for somebody with `max_hp`, or `None` if they keep the
    /// first one.
    pub(crate) fn phases_at(&self, max_hp: u32) -> Option<BossPhases> {
        let (shares, cards): (Vec<_>, Vec<_>) = self.phases.iter().cloned().unzip();
        (!cards.is_empty()).then(|| BossPhases {
            hp_thresholds: shares.iter().map(|hp| max_hp * hp / 100).collect(),
            cards,
            fired: 0,
        })
    }
}

/// One opponent in a duel.
#[derive(Debug, Clone, PartialEq)]
pub struct Foe {
    pub class: ClassId,
    pub at: (i32, i32),
    pub hp: Option<u32>,
    /// The script that they follow, as `pack/script`, and the cards it declares.
    pub script: Option<(String, Vec<Spellcard>)>,
}

/// A duel of Reimu and Marisa against the opponents of a pack.
#[derive(Debug, Clone, PartialEq)]
pub struct Duel {
    pub id: &'static str,
    pub about: &'static str,
    pub size: (u32, u32),
    /// The side of the opponents.
    pub side: FactionId,
    /// Where Reimu and Marisa start, if not in the middle of the left side.
    pub party: Option<[(i32, i32); 2]>,
    pub foes: Vec<Foe>,
    pub opening: &'static str,
    pub ending: &'static str,
}

/// Something that a pack puts into a zone.
#[derive(Clone)]
pub(crate) struct Placed {
    pub zone: String,
    pub place: Place,
    pub figure: Option<&'static str>,
}

/// Rows of ground laid over that of a zone.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ground {
    pub zone: String,
    pub at: (usize, usize),
    pub rows: Vec<String>,
}

/// Everything in one pack.
pub(crate) struct Pack {
    pub id: String,
    pub characters: Vec<Character>,
    pub duels: Vec<Duel>,
    pub grounds: Vec<Ground>,
    pub places: Vec<Placed>,
    /// Its chapter, and the one that comes before, unless it opens the story.
    pub chapter: Option<(Option<String>, Chapter)>,
    pub steps: Vec<Step>,
    /// WebAssembly modules by `pack/script`.
    pub scripts: BTreeMap<String, &'static [u8]>,
    /// Of every file that the rules depend on.
    pub digest: [u8; 32],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    /// For whoever reads the file.
    #[serde(rename = "name")]
    _name: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct CharacterFile {
    card: Vec<CardEntry>,
    character: Vec<CharacterEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardEntry {
    name: String,
    cost: u32,
    range: u32,
    #[serde(default)]
    area: Area,
    effect: Effect,
    #[serde(default)]
    rest: u32,
    #[serde(default)]
    declared: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Area {
    #[default]
    Single,
    Cross,
    Radius(u32),
    Beam(u32),
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum Effect {
    Damage(u32),
    Drain(u32),
    Freeze,
    Push(u32),
    Pull(u32),
    Glyph { damage: u32, duration: u32 },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CharacterEntry {
    class: ClassId,
    name: String,
    figure: String,
    bullet: String,
    color: String,
    ap: u32,
    mp: u32,
    hand: Vec<String>,
    #[serde(default)]
    phases: Vec<PhaseEntry>,
    counter: Option<CounterEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PhaseEntry {
    hp: u32,
    hand: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CounterEntry {
    name: String,
    after: u32,
    radius: u32,
    damage: u32,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct DuelFile {
    duel: Vec<DuelEntry>,
    script: Vec<ScriptEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DuelEntry {
    id: String,
    about: String,
    size: (u32, u32),
    #[serde(default)]
    side: Side,
    party: Option<[(i32, i32); 2]>,
    opening: String,
    ending: String,
    foes: Vec<FoeEntry>,
}

/// Whom the opponents of a duel belong to.
#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Side {
    #[default]
    None,
    Mansion,
    Mountain,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FoeEntry {
    who: String,
    at: (i32, i32),
    hp: Option<u32>,
    script: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptEntry {
    name: String,
    cards: Vec<CardEntry>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct PlaceFile {
    ground: Vec<Ground>,
    place: Vec<PlaceEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaceEntry {
    id: String,
    zone: String,
    at: (i32, i32),
    name: String,
    about: String,
    /// Who stands there. Without one it is something to look at.
    figure: Option<String>,
    /// The duel that anybody can ask for there.
    duel: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct StoryFile {
    chapter: Option<ChapterEntry>,
    step: Vec<StepEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChapterEntry {
    id: String,
    after: Option<String>,
    title: String,
    game: String,
    zones: Vec<String>,
    boss: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepEntry {
    id: String,
    place: String,
    goal: String,
    /// The duel to win. Without one, hearing the lines is enough.
    win: Option<String>,
    lines: Vec<(String, String)>,
    #[serde(default)]
    after: Vec<(String, String)>,
}

/// The opponents who come with the game, for the duels of any pack.
fn built_in(name: &str) -> Option<ClassId> {
    Some(match name {
        "Cirno" => CIRNO,
        "Remilia" => REMILIA,
        "Momiji" => MOMIJI,
        "Nitori" => NITORI,
        "Yuugi" => YUUGI,
        "Parsee" => PARSEE,
        "Komachi" => KOMACHI,
        _ => return None,
    })
}

/// The catalog is read once and lives as long as the program, like the content
/// that is compiled in.
pub(crate) fn keep(text: String) -> &'static str {
    text.leak()
}

pub(crate) fn keep_all<T>(items: Vec<T>) -> &'static [T] {
    items.leak()
}

fn said(lines: Vec<(String, String)>) -> &'static [Line] {
    let line = |(who, text)| Line {
        who: keep(who),
        text: keep(text),
    };
    keep_all(lines.into_iter().map(line).collect())
}

impl CardEntry {
    fn read(self) -> Spellcard {
        Spellcard {
            name: self.name.into(),
            ap_cost: self.cost,
            range: self.range,
            aoe: match self.area {
                Area::Single => AoeShape::Single,
                Area::Cross => AoeShape::Cross,
                Area::Radius(n) => AoeShape::Radius(n),
                Area::Beam(n) => AoeShape::Beam(n),
            },
            effect: match self.effect {
                Effect::Damage(n) => SpellEffect::Damage(n),
                Effect::Drain(n) => SpellEffect::Drain(n),
                Effect::Freeze => SpellEffect::Freeze,
                Effect::Push(n) => SpellEffect::Push(n),
                Effect::Pull(n) => SpellEffect::Pull(n),
                Effect::Glyph { damage, duration } => SpellEffect::Glyph { damage, duration },
            },
            cooldown: self.rest,
            declared: self.declared,
        }
    }
}

impl CharacterEntry {
    fn read(self, cards: &BTreeMap<String, Spellcard>) -> Result<Character, String> {
        let who = self.name.clone();
        let hand = |names: Vec<String>| -> Result<Vec<Spellcard>, String> {
            let find = |name: String| {
                let card = cards.get(&name).cloned();
                card.ok_or_else(|| format!("{who}: there is no card {name:?}"))
            };
            names.into_iter().map(find).collect()
        };
        let color = self.color.strip_prefix('#').filter(|c| c.len() == 6);
        let color = color.and_then(|c| u32::from_str_radix(c, 16).ok());
        let mut phases = Vec::new();
        for phase in self.phases {
            phases.push((phase.hp, hand(phase.hand)?));
        }
        Ok(Character {
            class: self.class,
            kit: KitSpec {
                spellcards: hand(self.hand)?,
                budgets: (self.ap, self.mp),
            },
            phases,
            counter: self.counter.map(|c| {
                let area = AoeShape::Radius(c.radius);
                let effect = SpellEffect::Damage(c.damage);
                Counter {
                    card: declared(card(keep(c.name), 0, 0, area, effect)),
                    hp: c.after,
                }
            }),
            color: color.ok_or_else(|| format!("{who}: the color is not like \"#c98ae0\""))?,
            name: keep(self.name),
            figure: keep(self.figure),
            bullet: keep(self.bullet),
        })
    }
}

/// Reads the files of a pack, and notes what is in them for the digest.
struct Folder<'a> {
    path: &'a Path,
    digest: Sha256,
}

impl Folder<'_> {
    fn bytes(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let bytes = std::fs::read(self.path.join(name)).map_err(|e| format!("{name}: {e}"))?;
        self.digest.update((name.len() as u64).to_le_bytes());
        self.digest.update(name);
        self.digest.update((bytes.len() as u64).to_le_bytes());
        self.digest.update(&bytes);
        Ok(bytes)
    }

    fn data<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, String> {
        let text = String::from_utf8(self.bytes(name)?).map_err(|e| format!("{name}: {e}"))?;
        toml::from_str(&text).map_err(|e| format!("{name}: {e}"))
    }

    /// A file that a pack can do without.
    fn data_if_any<T: DeserializeOwned + Default>(&mut self, name: &str) -> Result<T, String> {
        if self.path.join(name).exists() {
            self.data(name)
        } else {
            Ok(T::default())
        }
    }
}

impl Pack {
    /// Read the pack in `path`. Its id is the name of the folder.
    pub fn read(path: &Path) -> Result<Self, String> {
        let id = path.file_name().and_then(|name| name.to_str());
        let id = id.ok_or("the folder has no plain name")?.to_owned();
        let mut folder = Folder {
            path,
            digest: Sha256::new(),
        };
        let manifest: Manifest = folder.data("pack.toml")?;
        if manifest.format != FORMAT {
            return Err(format!(
                "it has format {}, and this game reads format {FORMAT}",
                manifest.format
            ));
        }

        let file: CharacterFile = folder.data_if_any("characters.toml")?;
        let mut cards = BTreeMap::new();
        for card in file.card {
            let card = card.read();
            if let Some(twice) = cards.insert(card.name.to_string(), card) {
                return Err(format!("two cards are called {:?}", twice.name));
            }
        }
        let characters = file.character.into_iter().map(|c| c.read(&cards));
        let characters = characters.collect::<Result<Vec<_>, _>>()?;

        let file: DuelFile = folder.data_if_any("duels.toml")?;
        let mut scripts = BTreeMap::new();
        let mut script_cards = BTreeMap::new();
        for script in file.script {
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
            if script.name.is_empty() || !script.name.chars().all(plain) {
                return Err(format!("{:?} is no name for a script", script.name));
            }
            let name = format!("{id}/{}", script.name);
            let module = folder.bytes(&format!("scripts/{}.wasm", script.name))?;
            let cards: Vec<_> = script.cards.into_iter().map(CardEntry::read).collect();
            scripts.insert(name.clone(), keep_all(module) as &[u8]);
            script_cards.insert(script.name, (name, cards));
        }
        let mut duels = Vec::new();
        for duel in file.duel {
            let mut foes = Vec::new();
            for foe in duel.foes {
                let own = characters.iter().find(|c| c.name == foe.who);
                let who = own.map(|c| c.class).or_else(|| built_in(&foe.who));
                let who = who.ok_or_else(|| format!("{}: who is {:?}?", duel.id, foe.who))?;
                let script = foe.script.map(|name| {
                    let known = script_cards.get(&name).cloned();
                    known.ok_or_else(|| format!("{}: there is no script {name:?}", duel.id))
                });
                foes.push(Foe {
                    class: who,
                    at: foe.at,
                    hp: foe.hp,
                    script: script.transpose()?,
                });
            }
            duels.push(Duel {
                id: keep(duel.id),
                about: keep(duel.about),
                size: duel.size,
                side: match duel.side {
                    Side::None => FACTION_UNALIGNED,
                    Side::Mansion => FACTION_SDM,
                    Side::Mountain => FACTION_MOUNTAIN,
                },
                party: duel.party,
                foes,
                opening: keep(duel.opening),
                ending: keep(duel.ending),
            });
        }

        let file: PlaceFile = folder.data_if_any("places.toml")?;
        let places = file.place.into_iter().map(|p| {
            let kind = match (p.duel, &p.figure) {
                (Some(duel), _) => PlaceKind::Encounter {
                    scenario: keep(duel),
                },
                (None, Some(_)) => PlaceKind::Person,
                (None, None) => PlaceKind::Landmark,
            };
            Placed {
                zone: p.zone,
                place: Place {
                    id: keep(p.id),
                    name: keep(p.name),
                    pos: p.at,
                    kind,
                    about: keep(p.about),
                },
                figure: p.figure.map(keep),
            }
        });
        let (grounds, places) = (file.ground, places.collect());

        let file: StoryFile = folder.data_if_any("story.toml")?;
        let chapter = file.chapter.map(|c| {
            let chapter = Chapter {
                id: keep(c.id),
                title: keep(c.title),
                game: keep(c.game),
                zone_path: keep_all(c.zones.into_iter().map(keep).collect()),
                boss_encounter: keep(c.boss),
            };
            (c.after, chapter)
        });
        let steps = match &chapter {
            None if !file.step.is_empty() => return Err("the story has no chapter".into()),
            None => Vec::new(),
            Some((_, chapter)) => {
                let step = |s: StepEntry| Step {
                    id: keep(s.id),
                    chapter: chapter.id,
                    place: keep(s.place),
                    objective: match s.win {
                        Some(duel) => Objective::Win(keep(duel)),
                        None => Objective::Talk,
                    },
                    goal: keep(s.goal),
                    lines: said(s.lines),
                    after: said(s.after),
                };
                file.step.into_iter().map(step).collect()
            }
        };
        Ok(Self {
            id,
            characters,
            duels,
            grounds,
            places,
            chapter,
            steps,
            scripts,
            digest: folder.digest.finalize().into(),
        })
    }
}
