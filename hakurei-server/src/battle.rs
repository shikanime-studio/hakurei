//! The battle actor (ADR-003, ADR-010): one per battle, sole owner of its state.
//!
//! The actor checks who may act, runs the pure `step` function, plays the
//! server's side, and saves the result before anyone sees it. A battle can
//! therefore stop anywhere and continue from its saved row, on this server or
//! another one.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_core::world::character::{ClassId, is_player_faction};
use hakurei_core::world::types::{EntityId, KitSpec};
use hakurei_core::world::{Command, Event, World, ai, step};
use kameo::actor::{ActorRef, WeakActorRef};
use kameo::error::Infallible;
use kameo::messages;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::battle_store::{BattleStore, StoreError};
use crate::lobby::seed_world;
use crate::obs;

/// How long the actor waits before it repeats a server turn it could not save.
const RETRY_DELAY: Duration = Duration::from_secs(1);

/// Who commands a player character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    pub subject: String,
    /// Whether the subject chose this character. The creator also commands the
    /// characters nobody chose, until another player takes one over.
    pub picked: bool,
}

/// Everything about a battle that changes while it is played. Entities without
/// a seat are played by the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BattleState {
    pub scenario: String,
    /// The subject who started the battle, and the only one who may restart it.
    pub creator: String,
    /// The story step whose duel this is, if it was started as one.
    #[serde(default)]
    pub story_step: Option<String>,
    /// Whether it was started at an encounter. Then the creator is tied to it,
    /// and fights again by challenging again.
    #[serde(default)]
    pub encounter: bool,
    pub seats: BTreeMap<EntityId, Seat>,
    pub world: World,
    /// The creator's level when the battle was made, which its enemies match.
    /// Unknown for battles saved before it was recorded.
    #[serde(default)]
    pub level: Option<u32>,
}

/// A battle with the world it started from.
#[derive(Debug, Clone, PartialEq)]
pub struct Battle {
    pub start: World,
    pub state: BattleState,
}

impl Battle {
    /// Seat `creator` in a fresh `world`: they picked the character of `class`
    /// and command the rest of the player side too.
    pub fn new(
        scenario: impl Into<String>,
        world: World,
        creator: &str,
        class: ClassId,
        kit: KitSpec,
    ) -> Result<(Self, EntityId), BattleError> {
        let players = world
            .entities
            .values()
            .filter(|e| is_player_faction(e.faction));
        let seats = players
            .map(|e| {
                let seat = Seat {
                    subject: creator.to_string(),
                    picked: false,
                };
                (e.id, seat)
            })
            .collect();
        let mut battle = Battle {
            start: world.clone(),
            state: BattleState {
                scenario: scenario.into(),
                creator: creator.to_string(),
                story_step: None,
                encounter: false,
                seats,
                world,
                level: None,
            },
        };
        let entity = battle.claim(creator, class, kit)?;
        Ok((battle, entity))
    }

    /// Give `subject` the character of `class`, carrying `kit`.
    fn claim(
        &mut self,
        subject: &str,
        class: ClassId,
        kit: KitSpec,
    ) -> Result<EntityId, BattleError> {
        let state = &mut self.state;
        if state.world != self.start {
            return Err(BattleError::AlreadyStarted);
        }
        let (&entity, seat) = state
            .seats
            .iter_mut()
            .find(|(id, _)| state.world.entities.get(id).map(|e| e.class) == Some(class))
            .ok_or(BattleError::NoSuchCharacter(class))?;
        if seat.picked && seat.subject != subject {
            return Err(BattleError::CharacterTaken(class));
        }
        *seat = Seat {
            subject: subject.to_string(),
            picked: true,
        };
        state.world.equip(entity, kit);
        self.start = state.world.clone();
        Ok(entity)
    }

    /// Go back to the start, against enemies eased by the creator's recent
    /// `losses`. The party keeps its kits.
    fn restart(&mut self, losses: &HashMap<String, u32>) {
        if let Some(level) = self.state.level {
            let (_, mut fresh) = seed_world(&self.state.scenario, level, losses);
            for id in self.state.seats.keys() {
                if let Some(member) = self.start.entities.get(id) {
                    fresh.entities.insert(*id, member.clone());
                }
            }
            self.start = fresh;
        }
        self.state.world = self.start.clone();
    }
}

impl BattleState {
    fn commands(&self, subject: &str, entity: EntityId) -> bool {
        self.seats
            .get(&entity)
            .is_some_and(|s| s.subject == subject)
    }

    /// Whether the server, not a player, has to act next. That includes ending
    /// the turn of a character who died as the turn began.
    fn server_acts(&self) -> bool {
        let active = self.world.active_entity;
        let alive = self.world.entities.get(&active).is_some_and(|e| e.alive);
        !self.world.is_over() && !(alive && self.seats.contains_key(&active))
    }

    /// How a finished battle ended for each player in it, ordered by subject.
    /// The player factions fight as one alliance, so they win and lose together.
    fn results(&self) -> BTreeMap<String, BattleOutcome> {
        let outcome = match self.world.winner {
            Some(winner) if is_player_faction(winner) => Outcome::Win,
            Some(_) => Outcome::Loss,
            None => Outcome::Draw,
        };
        let result = |seat: &Seat| {
            let outcome = BattleOutcome {
                outcome,
                scenario: self.scenario.clone(),
            };
            (seat.subject.clone(), outcome)
        };
        self.seats.values().map(result).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattleError {
    NotFound(u64),
    NotYourCharacter(EntityId),
    NotYourBattle,
    NoSuchCharacter(ClassId),
    CharacterTaken(ClassId),
    AlreadyStarted,
    /// The player left, or started another battle, at the same moment.
    Engaged,
    NoRestart,
    /// This actor no longer owns the battle. Nothing was changed.
    Moved,
    /// Nothing was changed; the caller may try again.
    Unavailable(String),
}

impl std::fmt::Display for BattleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "battle {id} not found"),
            Self::NotYourCharacter(e) => write!(f, "entity {e} is not under your command"),
            Self::NotYourBattle => write!(f, "only the player who started a battle may restart it"),
            Self::NoSuchCharacter(c) => write!(f, "no character of class {c} in this battle"),
            Self::CharacterTaken(c) => {
                write!(f, "character class {c} already claimed by another player")
            }
            Self::AlreadyStarted => write!(f, "the battle has already started"),
            Self::Engaged => write!(f, "you are not at the encounter any more"),
            Self::NoRestart => write!(f, "challenge the encounter again instead"),
            Self::Moved => write!(f, "the battle moved to another server, try again"),
            Self::Unavailable(why) => write!(f, "battle unavailable, try again: {why}"),
        }
    }
}

impl std::error::Error for BattleError {}

impl From<BattleError> for tonic::Status {
    fn from(e: BattleError) -> Self {
        let message = e.to_string();
        match e {
            BattleError::NotFound(_) | BattleError::NoSuchCharacter(_) => Self::not_found(message),
            BattleError::NotYourCharacter(_) | BattleError::NotYourBattle => {
                Self::permission_denied(message)
            }
            BattleError::CharacterTaken(_) => Self::already_exists(message),
            BattleError::AlreadyStarted | BattleError::Engaged | BattleError::NoRestart => {
                Self::failed_precondition(message)
            }
            BattleError::Moved | BattleError::Unavailable(_) => Self::unavailable(message),
        }
    }
}

pub struct BattleArgs {
    pub id: u64,
    pub battle: Battle,
    pub revision: u64,
    pub store: BattleStore,
    /// Pause before the server plays a turn, so a player can follow it.
    pub ai_pace: Duration,
    /// Where the actor publishes each saved world.
    pub view: watch::Sender<Arc<World>>,
}

pub struct BattleActor {
    args: BattleArgs,
    me: WeakActorRef<Self>,
}

impl kameo::Actor for BattleActor {
    type Args = BattleArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, me: ActorRef<Self>) -> Result<Self, Infallible> {
        let actor = Self {
            args,
            me: me.downgrade(),
        };
        // A battle loaded in the middle of a server turn has to continue.
        actor.schedule_server_turn(actor.args.ai_pace);
        Ok(actor)
    }
}

#[messages]
impl BattleActor {
    /// Apply a player's command. Returns whether the rules allowed it.
    #[message(derive(Clone))]
    pub async fn play(&mut self, subject: String, command: Command) -> Result<bool, BattleError> {
        let state = &self.args.battle.state;
        let entity = match &command {
            Command::Move { actor, .. } => *actor,
            Command::ApplySpellcard { caster, .. } => *caster,
            Command::EndTurn => state.world.active_entity,
        };
        if !state.commands(&subject, entity) {
            return Err(BattleError::NotYourCharacter(entity));
        }
        let (world, events) = step(state.world.clone(), command);
        if events == [Event::Rejected] {
            return Ok(false);
        }
        self.commit(world).await?;
        Ok(true)
    }

    /// Take a character over in a battle that has not started.
    #[message(derive(Clone))]
    pub async fn claim(
        &mut self,
        subject: String,
        class: ClassId,
        kit: KitSpec,
    ) -> Result<EntityId, BattleError> {
        let mut next = self.args.battle.clone();
        let entity = next.claim(&subject, class, kit)?;
        self.save(next, true).await?;
        Ok(entity)
    }

    /// Play a practice battle again from its start.
    #[message(derive(Clone))]
    pub async fn restart(
        &mut self,
        subject: String,
        losses: HashMap<String, u32>,
    ) -> Result<(), BattleError> {
        if self.args.battle.state.creator != subject {
            return Err(BattleError::NotYourBattle);
        }
        if self.args.battle.state.encounter {
            return Err(BattleError::NoRestart);
        }
        let mut next = self.args.battle.clone();
        next.restart(&losses);
        self.save(next, true).await
    }

    #[message(derive(Clone))]
    pub fn seats(&self) -> Result<BTreeMap<EntityId, Seat>, BattleError> {
        Ok(self.args.battle.state.seats.clone())
    }

    #[message(derive(Clone))]
    pub fn story_step(&self) -> Result<Option<String>, BattleError> {
        Ok(self.args.battle.state.story_step.clone())
    }

    /// Play one server turn, unless the battle moved on since it was scheduled.
    #[message]
    pub async fn server_turn(&mut self, revision: u64) {
        let state = &self.args.battle.state;
        if revision != self.args.revision || !state.server_acts() {
            return;
        }
        match self.commit(ai::play_turn(state.world.clone())).await {
            // The new owner plays it.
            Ok(()) | Err(BattleError::Moved) => {}
            Err(e) => {
                tracing::warn!(battle = self.args.id, error = %e, "server turn not saved; will retry");
                self.schedule_server_turn(RETRY_DELAY);
            }
        }
    }
}

impl BattleActor {
    async fn commit(&mut self, world: World) -> Result<(), BattleError> {
        let mut next = self.args.battle.clone();
        next.state.world = world;
        self.save(next, false).await
    }

    /// Make `next` the battle: save it, then publish it and let the server
    /// play. If it cannot be saved, nothing changes.
    async fn save(&mut self, next: Battle, start_changed: bool) -> Result<(), BattleError> {
        let BattleArgs {
            id,
            battle,
            revision,
            store,
            ..
        } = &self.args;
        let id = *id;
        let ended = next.state.world.is_over() && !battle.state.world.is_over();
        let results = if ended {
            next.state.results()
        } else {
            BTreeMap::new()
        };
        match store
            .save(id, *revision, &next, start_changed, results)
            .await
        {
            Ok(()) => {
                if ended {
                    let winner = next.state.world.winner.map_or(-1, i64::from);
                    obs::metrics()
                        .battles_ended
                        .add(1, &[obs::kv("winner_faction", winner)]);
                }
                self.adopt(next, *revision + 1);
                Ok(())
            }
            Err(StoreError::Conflict) => {
                // Another server owns the battle now, or our last save went
                // through without us hearing of it. Either way this copy is
                // out of date. Stopping also ends the streams that show it.
                let me = self.me.clone();
                tokio::spawn(async move {
                    if let Some(me) = me.upgrade() {
                        let _ = me.stop_gracefully().await;
                    }
                });
                Err(BattleError::Moved)
            }
            Err(e) => Err(self.store_failed(e)),
        }
    }

    fn store_failed(&self, e: StoreError) -> BattleError {
        tracing::error!(battle = self.args.id, error = %e, "battle store failed");
        obs::metrics()
            .errors
            .add(1, &[obs::kv("op", "battle_store")]);
        BattleError::Unavailable("storage failed".into())
    }

    fn adopt(&mut self, battle: Battle, revision: u64) {
        self.args
            .view
            .send_replace(Arc::new(battle.state.world.clone()));
        self.args.battle = battle;
        self.args.revision = revision;
        self.schedule_server_turn(self.args.ai_pace);
    }

    fn schedule_server_turn(&self, delay: Duration) {
        if !self.args.battle.state.server_acts() {
            return;
        }
        let me = self.me.clone();
        let revision = self.args.revision;
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            // Gone when the battle was unloaded meanwhile; loading it again
            // schedules the turn again.
            if let Some(me) = me.upgrade() {
                let _ = me.tell(ServerTurn { revision }).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::sim::kit_for_tier;
    use hakurei_core::world::{MARISA, REIMU};

    fn skirmish() -> Battle {
        let world = hakurei_content::find_scenario("skirmish").build().unwrap();
        Battle::new("skirmish", world, "a", REIMU, kit_for_tier(REIMU, 1))
            .unwrap()
            .0
    }

    #[test]
    fn creator_commands_the_party_until_a_friend_takes_a_character() {
        let mut battle = skirmish();
        assert!(battle.state.commands("a", 0) && battle.state.commands("a", 1));
        assert!(!battle.state.commands("a", 2), "enemies are the server's");

        let kit = || kit_for_tier(MARISA, 2);
        assert_eq!(battle.claim("b", MARISA, kit()), Ok(1));
        assert!(battle.state.commands("b", 1) && !battle.state.commands("a", 1));
        assert_eq!(
            battle.claim("c", MARISA, kit()),
            Err(BattleError::CharacterTaken(MARISA))
        );
        assert_eq!(battle.start, battle.state.world, "a restart keeps the kit");
        assert_eq!(battle.start.turn_order, vec![0, 1, 2, 3]);
    }

    #[test]
    fn restart_eases_the_enemies_and_keeps_the_party() {
        let hp = |b: &Battle, id: u32| b.state.world.entities[&id].max_hp;
        let losses = |n| HashMap::from([("skirmish".to_string(), n)]);
        let mut battle = skirmish();
        battle.restart(&losses(3));
        assert_eq!(hp(&battle, 2), 100, "a battle of unknown level stays as is");

        battle.state.level = Some(1);
        let kit = battle.start.entities[&0].clone();
        battle.state.world = step(battle.state.world, Command::EndTurn).0;
        battle.restart(&losses(1));
        assert_eq!(hp(&battle, 2), 100, "one loss changes nothing");
        battle.restart(&losses(3));
        assert_eq!(hp(&battle, 2), 60);
        assert_eq!(battle.state.world, battle.start);
        assert_eq!(battle.start.entities[&0], kit);
        assert_eq!(battle.start.turn_order, vec![0, 1, 2, 3]);
    }

    #[test]
    fn nobody_joins_a_running_battle() {
        let mut battle = skirmish();
        battle.state.world = step(battle.state.world, Command::EndTurn).0;
        assert_eq!(
            battle.claim("b", MARISA, kit_for_tier(MARISA, 1)),
            Err(BattleError::AlreadyStarted)
        );
    }

    #[test]
    fn allies_share_the_result() {
        let mut state = skirmish().state;
        state.seats.get_mut(&1).unwrap().subject = "b".into();
        // The simulation names one faction even when both allies survive.
        for (winner, expected) in [
            (Some(0), Outcome::Win),
            (Some(1), Outcome::Win),
            (Some(2), Outcome::Loss),
            (None, Outcome::Draw),
        ] {
            state.world.winner = winner;
            let results = state.results();
            assert_eq!(results.len(), 2, "one result per player");
            assert!(results.values().all(|r| r.outcome == expected));
        }
    }

    #[test]
    fn server_ends_the_turn_of_a_dead_player() {
        let mut state = skirmish().state;
        assert!(!state.server_acts());
        state.world.entities.get_mut(&0).unwrap().alive = false;
        assert!(state.server_acts());
        assert_eq!(ai::play_turn(state.world).active_entity, 1);
    }
}
