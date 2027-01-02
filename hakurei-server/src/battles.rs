//! Hakurei's battles as rooms of the game server SDK: what a player can ask of
//! one, when the server acts, and what a battle changes outside itself.

use std::collections::BTreeMap;
use std::time::Duration;

use hakurei_content::{
    Item, MATERIALS_PER_WIN, OFFERING, OFFERINGS_PER_WIN, contested_by, fight_place, material_of,
};
use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_core::world::character::ClassId;
use hakurei_core::world::types::{EntityId, KitSpec};
use hakurei_core::world::{self, Event, ai, step};
use hakurei_gameserver::{Command, Game, Rooms, Step, StoreError};
use hakurei_script_host::Scripts;
use sqlx::PgConnection;

use crate::accounts::Player;
use crate::bags::BagStore;
use crate::battle::{Battle, BattleError};
use crate::contests::ContestStore;
use crate::features::Features;
use crate::incidents::IncidentStore;
use crate::lobby::NewDuel;
use crate::locations::{LocationStore, SIGHT, Spot};
use crate::news::{self, NewsStore};
use crate::obs;
use crate::ranks::RankStore;
use crate::sheet::SheetStore;
use crate::story::StoryStore;
use crate::world::Feature;

pub type Battles = Rooms<BattleRules>;

/// What battles share.
pub struct BattleRules {
    /// Pause before the server plays a turn, so a player can follow it.
    pub ai_pace: Duration,
    pub sheets: SheetStore,
    pub story: StoryStore,
    pub locations: LocationStore,
    pub features: Features,
    pub scripts: Scripts,
}

/// What a battle changes in the world around it.
pub enum Effect {
    /// Its creator started it at an encounter, and cannot leave before it ends.
    Started(Spot, Option<&'static Item>),
    /// This subject joins its creator, and is tied to it from now on.
    Joined(String, Option<&'static Item>),
    /// Nobody came to spar with its creator.
    CalledOff,
    /// This subject gives up, and the others play on.
    Left(String),
    /// It is over, and this is how for each player.
    Ended(BTreeMap<String, BattleOutcome>),
}

type StepOf<R> = Result<Step<R, Effect>, BattleError>;

/// The story step that this result wins. A battle fought outside the story wins
/// none, even with the same opponents.
fn won_step<'a>(battle: &'a Battle, outcome: &BattleOutcome) -> Option<&'a str> {
    let step = battle.state.story_step.as_deref()?;
    (outcome.outcome == Outcome::Win).then_some(step)
}

/// What a winner finds: the material of the region, and offerings. Practice gives
/// nothing. Ordered by item, like everything that changes a bag.
fn spoils(battle: &Battle, outcome: &BattleOutcome) -> Option<[(&'static str, u32); 2]> {
    let won = battle.state.encounter && outcome.outcome == Outcome::Win;
    let (zone, _) = fight_place(&battle.state.scenario).filter(|_| won)?;
    let mut found = [
        (material_of(zone.id)?.id, MATERIALS_PER_WIN),
        (OFFERING, OFFERINGS_PER_WIN),
    ];
    found.sort();
    Some(found)
}

/// Who won a duel that the newspaper counts, or nobody if it was lost. Practice
/// and a draw are no news.
fn told<'a>(battle: &Battle, results: &'a BTreeMap<String, BattleOutcome>) -> Option<Vec<&'a str>> {
    let with = |wanted: Outcome| {
        let those = results.iter().filter(move |(_, r)| r.outcome == wanted);
        those.map(|(subject, _)| subject.as_str())
    };
    let winners: Vec<_> = with(Outcome::Win).collect();
    let decided = !winners.is_empty() || with(Outcome::Loss).next().is_some();
    (battle.state.encounter && decided).then_some(winners)
}

/// Take the item a player brings out of their bag.
async fn use_up(
    db: &mut PgConnection,
    subject: &str,
    item: Option<&Item>,
) -> Result<(), StoreError<BattleError>> {
    match item {
        Some(item) if !BagStore::take(db, subject, item.id, 1).await? => {
            Err(StoreError::Refused(BattleError::NoItem))
        }
        _ => Ok(()),
    }
}

impl BattleRules {
    /// Those of these players for whom a feature is on.
    async fn who_has<'a>(&self, feature: Feature, subjects: &[&'a str]) -> Vec<&'a str> {
        let mut those = Vec::new();
        for subject in subjects {
            if self.features.is_on(feature, subject).await {
                those.push(*subject);
            }
        }
        those
    }

    async fn credit_in_memory(&self, battle: &Battle, results: &BTreeMap<String, BattleOutcome>) {
        for (subject, outcome) in results {
            let earns = self.features.is_on(Feature::Experience, subject).await;
            self.sheets.credit_in_memory(subject, outcome, earns);
            if let Some(step) = won_step(battle, outcome) {
                self.story.credit_in_memory(subject, step);
            }
            if outcome.outcome == Outcome::Loss {
                self.locations.retreat_in_memory(subject);
            }
        }
    }
}

impl Game for BattleRules {
    type Room = Battle;
    type Effect = Effect;
    type Error = BattleError;

    /// A player is paid, free to walk again, and at the shrine after a defeat,
    /// exactly when the end of the battle is on record.
    async fn settle(
        &self,
        id: u64,
        battle: &Battle,
        effect: &Effect,
        db: Option<&mut PgConnection>,
    ) -> Result<(), StoreError<BattleError>> {
        let Some(db) = db else {
            // Without a database, bags are empty and nobody is tied to a battle.
            if let Effect::Started(_, Some(_)) | Effect::Joined(_, Some(_)) = effect {
                return Err(StoreError::Refused(BattleError::NoItem));
            }
            if let Effect::Ended(results) = effect {
                self.credit_in_memory(battle, results).await;
            }
            return Ok(());
        };
        let creator = &battle.state.creator;
        match effect {
            Effect::Started(at, item) => {
                use_up(db, creator, *item).await?;
                if !LocationStore::engage(db, creator, *at, id).await? {
                    return Err(StoreError::Refused(BattleError::Engaged));
                }
                let mut seats = battle.state.seats.values();
                let host = seats.find(|seat| battle.state.ranked && seat.subject == *creator);
                if let Some(host) = host.and_then(|seat| seat.player.as_ref())
                    && !RankStore::wait(db, host.number, id).await?
                {
                    return Err(StoreError::Refused(BattleError::SomebodyWaits));
                }
            }
            Effect::Joined(subject, item) => {
                use_up(db, subject, *item).await?;
                // A ranked duel brings players together from anywhere.
                let reach = if battle.state.ranked { i32::MAX } else { SIGHT };
                if !LocationStore::join(db, subject, creator, id, reach).await? {
                    return Err(StoreError::Refused(BattleError::TooFar));
                }
                if battle.state.ranked {
                    RankStore::stop_waiting(db, id).await?;
                }
            }
            Effect::Left(subject) => {
                LocationStore::release(db, subject, id, true).await?;
            }
            Effect::CalledOff => {
                LocationStore::release(db, creator, id, false).await?;
                if battle.state.ranked {
                    RankStore::stop_waiting(db, id).await?;
                }
            }
            Effect::Ended(results) if battle.state.sparring.is_some() => {
                // Nobody was hurt, so everybody stays where they are.
                for subject in results.keys() {
                    LocationStore::release(db, subject, id, false).await?;
                }
                if battle.state.ranked {
                    RankStore::settle(db, id, results).await?;
                }
            }
            Effect::Ended(results) => {
                // Ordered by subject, so two battles that end together lock the
                // rows they share in the same order.
                for (subject, outcome) in results {
                    let earns = self.features.is_on(Feature::Experience, subject).await;
                    SheetStore::credit(db, subject, outcome, earns).await?;
                    if let Some(step) = won_step(battle, outcome) {
                        StoryStore::credit(db, subject, step).await?;
                    }
                    if let Some(found) = spoils(battle, outcome)
                        && self.features.is_on(Feature::Materials, subject).await
                    {
                        for (item, count) in found {
                            BagStore::put(db, subject, item, count).await?;
                        }
                    }
                    let lost = outcome.outcome == Outcome::Loss;
                    LocationStore::release(db, subject, id, lost).await?;
                }
                // Last, because all duels of a kind share these rows.
                if let Some(winners) = told(battle, results) {
                    let scenario = &battle.state.scenario;
                    let week = news::this_week();
                    NewsStore::note_duel(db, week, scenario, &winners).await?;
                    let helpful = self.who_has(Feature::SharedIncidents, &winners).await;
                    IncidentStore::credit(db, week, &helpful).await?;
                    if let Some(zone) = contested_by(scenario) {
                        let faithful = self.who_has(Feature::FactionContests, &winners).await;
                        ContestStore::credit(db, week, zone.id, &faithful).await?;
                    }
                }
            }
        }
        Ok(())
    }

    fn settled(&self, battle: &Battle, effect: &Effect) {
        if let Effect::Ended(_) = effect {
            let winner = battle.state.world.winner.map_or(-1, i64::from);
            obs::metrics()
                .battles_ended
                .add(1, &[obs::kv("winner_faction", winner)]);
        }
    }

    /// The server's own turn, or else the end of a wait or of a player's turn.
    fn timer(&self, battle: &Battle) -> Option<Duration> {
        let state = &battle.state;
        if state.server_acts() {
            return Some(self.ai_pace);
        }
        state.time_left().filter(|_| !state.world.is_over())
    }

    fn on_timer(&self, battle: &mut Battle) -> Option<Effect> {
        if battle.state.server_acts() {
            let world = ai::play_turn(self.scripts.begin_turn(battle.state.world.clone()));
            return battle.advance(world, true, false).map(Effect::Ended);
        }
        if battle.state.waiting {
            if battle.state.sparring.is_some() {
                battle.call_off();
                return Some(Effect::CalledOff);
            }
            battle.stop_waiting();
            return None;
        }
        let world = battle.state.world.clone();
        let world = match battle.state.stands_in() {
            true => ai::play_turn(world),
            false => step(world, world::Command::EndTurn).0,
        };
        battle.advance(world, true, true).map(Effect::Ended)
    }
}

/// Apply a player's command. Replies whether the rules allowed it.
#[derive(Clone)]
pub struct Play {
    pub subject: String,
    pub command: world::Command,
}

impl Command<BattleRules> for Play {
    type Reply = bool;

    fn apply(self, _: &BattleRules, battle: &mut Battle) -> StepOf<bool> {
        let state = &battle.state;
        let entity = match &self.command {
            world::Command::Move { actor, .. } => *actor,
            world::Command::ApplySpellcard { caster, .. } => *caster,
            world::Command::EndTurn => state.world.active_entity,
        };
        if !state.commands(&self.subject, entity) {
            return Err(BattleError::NotYourCharacter(entity));
        }
        if state.waiting {
            return Err(BattleError::Waiting);
        }
        let turn_ends = self.command == world::Command::EndTurn;
        let (world, events) = step(state.world.clone(), self.command);
        if events == [Event::Rejected] {
            return Ok(Step::Unchanged(false));
        }
        let results = battle.advance(world, turn_ends, false);
        Ok(Step::Changed(true, results.map(Effect::Ended)))
    }
}

/// Take a character over in a battle that has not started.
#[derive(Clone)]
pub struct Claim {
    pub subject: String,
    pub player: Player,
    pub class: ClassId,
    pub kit: KitSpec,
    /// What they take out of their bag for this.
    pub item: Option<&'static Item>,
    /// Whether they look for a ranked duel.
    pub ranked: bool,
}

impl Command<BattleRules> for Claim {
    type Reply = EntityId;

    fn apply(self, _: &BattleRules, battle: &mut Battle) -> StepOf<EntityId> {
        if battle.state.ranked != self.ranked {
            return Err(BattleError::NotAsked);
        }
        let mut seats = battle.state.seats.values();
        let new = seats.all(|seat| seat.subject != self.subject);
        let spars = battle.state.sparring.is_some();
        let joins = spars || new && battle.state.encounter;
        if self.item.is_some() && (spars || !joins) {
            return Err(BattleError::ItemRefused);
        }
        let entity = battle.claim(&self.subject, self.class, self.kit)?;
        battle.state.introduce(&self.subject, &self.player);
        if let Some(item) = self.item {
            battle.bring(entity, item);
        }
        let effect = joins.then_some(Effect::Joined(self.subject, self.item));
        Ok(Step::Changed(entity, effect))
    }
}

/// Stop waiting for the creator's group.
#[derive(Clone)]
pub struct Begin {
    pub subject: String,
}

impl Command<BattleRules> for Begin {
    type Reply = ();

    fn apply(self, _: &BattleRules, battle: &mut Battle) -> StepOf<()> {
        if battle.state.creator != self.subject {
            return Err(BattleError::NotYourBattle);
        }
        if !battle.state.waiting {
            return Ok(Step::Unchanged(()));
        }
        if battle.state.sparring.is_some() {
            return Err(BattleError::Waiting);
        }
        battle.stop_waiting();
        Ok(Step::Changed((), None))
    }
}

/// Say no to the player who asks to spar. It does nothing once that is over.
#[derive(Clone)]
pub struct Decline {
    pub subject: String,
}

impl Command<BattleRules> for Decline {
    type Reply = ();

    fn apply(self, _: &BattleRules, battle: &mut Battle) -> StepOf<()> {
        if battle.state.sparring != Some(self.subject) {
            return Err(BattleError::NotAsked);
        }
        if !battle.state.waiting {
            return Ok(Step::Unchanged(()));
        }
        battle.call_off();
        Ok(Step::Changed((), Some(Effect::CalledOff)))
    }
}

/// Take a player out of a battle that others play on. Replies false if nobody
/// else plays, or it is over. Then nothing changes. Who gives up while sparring
/// loses to the other.
#[derive(Clone)]
pub struct Leave {
    pub subject: String,
}

impl Command<BattleRules> for Leave {
    type Reply = bool;

    fn apply(self, _: &BattleRules, battle: &mut Battle) -> StepOf<bool> {
        if battle.state.sparring.is_some() && !battle.state.world.is_over() {
            if battle.state.waiting {
                battle.call_off();
                return Ok(Step::Changed(true, Some(Effect::CalledOff)));
            }
            battle.state.concede(&self.subject);
            let results = battle.state.results();
            return Ok(Step::Changed(true, Some(Effect::Ended(results))));
        }
        if battle.state.world.is_over() || !battle.state.leave(&self.subject) {
            return Ok(Step::Unchanged(false));
        }
        Ok(Step::Changed(true, Some(Effect::Left(self.subject))))
    }
}

/// Play a practice battle again from its start.
#[derive(Clone)]
pub struct Restart {
    pub subject: String,
    pub rules: NewDuel,
}

impl Command<BattleRules> for Restart {
    type Reply = ();

    fn apply(self, _: &BattleRules, battle: &mut Battle) -> StepOf<()> {
        if battle.state.creator != self.subject {
            return Err(BattleError::NotYourBattle);
        }
        if battle.state.encounter || battle.state.sparring.is_some() {
            return Err(BattleError::NoRestart);
        }
        battle.restart(&self.rules);
        Ok(Step::Changed((), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::sim::kit_for_tier;
    use hakurei_core::world::{MARISA, REIMU};
    use hakurei_gameserver::cluster::Cluster;

    /// A duel of two players, in which the first turn is over in 20 ms.
    async fn hurried(away: bool) -> (Battles, u64) {
        let world = hakurei_content::find_scenario("skirmish").build().unwrap();
        let (mut battle, _) =
            Battle::new("skirmish", world, "a", REIMU, kit_for_tier(REIMU, 1)).unwrap();
        battle.state.encounter = true;
        battle.claim("b", MARISA, kit_for_tier(MARISA, 1)).unwrap();
        battle.state.seats.get_mut(&0).unwrap().absent = away;
        battle.state.deadline = battle.state.deadline.map(|at| at - 59_980);
        let rules = BattleRules {
            ai_pace: Duration::ZERO,
            sheets: SheetStore::default(),
            story: StoryStore::default(),
            locations: LocationStore::default(),
            features: Features::default(),
            scripts: Scripts::default(),
        };
        let battles = Battles::new(rules, None, Cluster::alone());
        let id = battles.create(battle, None).await.unwrap();
        (battles, id)
    }

    #[tokio::test]
    async fn the_server_plays_the_turn_of_a_partner_who_is_gone() {
        for (away, plays) in [(false, false), (true, true)] {
            let (battles, id) = hurried(away).await;
            let mut view = battles.view(id).await.unwrap().state;
            let first = view.borrow().world.entities[&0].pos;
            let next = view.wait_for(|state| state.world.active_entity == 1);
            let state = next.await.unwrap().clone();
            assert!(state.seats[&0].absent, "still away");
            assert_eq!(state.world.entities[&0].pos != first, plays);
        }
    }

    #[tokio::test]
    async fn a_turn_nobody_plays_passes() {
        let (battles, id) = hurried(false).await;

        let mut view = battles.view(id).await.unwrap().state;
        let next = view.wait_for(|state| state.world.active_entity == 1);
        let state = next.await.unwrap().clone();
        assert!(state.seats[&0].absent && !state.seats[&1].absent);
        let left = state.time_left().unwrap();
        assert!(left > Duration::from_secs(50), "a whole turn, not {left:?}");
        let (subject, command) = ("b".to_string(), world::Command::EndTurn);
        assert_eq!(battles.ask(id, Play { subject, command }).await, Ok(true));
        let next = view.wait_for(|state| state.world.active_entity == 0);
        let left = next.await.unwrap().time_left().unwrap();
        assert!(left <= Duration::from_secs(10), "still away, but {left:?}");
    }
}
