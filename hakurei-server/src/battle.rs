//! The battle actor (ADR-003, ADR-010): one per battle, sole owner of its state.
//!
//! The actor checks who may act, runs the pure `step` function, plays the
//! server's side, and saves the result before anyone sees it. A battle can
//! therefore stop anywhere and continue from its saved row, on this server or
//! another one.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_core::world::character::{ClassId, is_player_faction};
use hakurei_core::world::types::{EntityId, KitSpec};
use hakurei_core::world::{Command, Event, World, ai, step};
use kameo::actor::{ActorRef, WeakActorRef};
use kameo::error::Infallible;
use kameo::messages;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::accounts::Player;
use crate::battle_store::{BattleStore, Company, StoreError};
use crate::lobby::seed_world;
use crate::obs;

/// How long the actor waits before it repeats a server turn it could not save.
const RETRY_DELAY: Duration = Duration::from_secs(1);
/// How long a battle waits for the group of its creator.
const WAIT_LIMIT: Duration = Duration::from_secs(60);
/// How long a turn may take while another player waits for it, and how long once
/// its player has let one pass without doing anything.
const TURN_LIMIT: Duration = Duration::from_secs(60);
const ABSENT_LIMIT: Duration = Duration::from_secs(10);

/// Milliseconds since 1970, which mean the same after the battle has moved to
/// another server.
fn unix_ms() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |since| since.as_millis() as u64)
}

/// Who commands a player character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    pub subject: String,
    /// Whether the subject chose this character. The creator also commands the
    /// characters nobody chose, until another player takes one over.
    pub picked: bool,
    /// How others see the subject. Unknown for battles saved before it was
    /// recorded.
    #[serde(default)]
    pub player: Option<Player>,
    /// Whether the last turn passed without a command.
    #[serde(default)]
    pub absent: bool,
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
    /// Whether the battle waits for the creator's group. Nobody can act yet.
    #[serde(default)]
    pub waiting: bool,
    /// When the wait or the turn ends by itself, as `unix_ms`. Only set when
    /// somebody else waits for it.
    #[serde(default)]
    pub deadline: Option<u64>,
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
                    player: None,
                    absent: false,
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
                waiting: false,
                deadline: None,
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
            player: None,
            absent: false,
        };
        state.world.equip(entity, kit);
        self.start = state.world.clone();
        if state.is_shared() {
            // The one it waited for is here.
            state.waiting = false;
            state.time_turn();
        }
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
    /// Note how others see `subject`.
    pub fn introduce(&mut self, subject: &str, player: &Player) {
        for seat in self.seats.values_mut().filter(|s| s.subject == subject) {
            seat.player = Some(player.clone());
        }
    }

    /// Hold the first turn back until somebody joins, for a while.
    pub fn wait_for_group(&mut self) {
        self.waiting = true;
        self.deadline = Some(unix_ms() + WAIT_LIMIT.as_millis() as u64);
    }

    /// Whether more than one player plays.
    fn is_shared(&self) -> bool {
        let mut subjects = self.seats.values().map(|seat| &seat.subject);
        let first = subjects.next();
        subjects.any(|subject| Some(subject) != first)
    }

    /// Give the turn that begins its time. Practice takes as long as it likes:
    /// an agent may think for minutes.
    fn time_turn(&mut self) {
        let timed = self.encounter && self.is_shared() && !self.world.is_over();
        let seat = self.seats.get(&self.world.active_entity);
        let seat = seat.filter(|_| timed && !self.server_acts());
        self.deadline = seat.map(|seat| {
            let limit = if seat.absent {
                ABSENT_LIMIT
            } else {
                TURN_LIMIT
            };
            unix_ms() + limit.as_millis() as u64
        });
    }

    /// How long until the wait or the turn ends by itself.
    pub fn time_left(&self) -> Option<Duration> {
        let deadline = self.deadline?;
        Some(Duration::from_millis(deadline.saturating_sub(unix_ms())))
    }

    /// Hand the characters of `subject` to another player. False if there is
    /// none.
    fn leave(&mut self, subject: &str) -> bool {
        let heir = self.seats.values().find(|seat| seat.subject != subject);
        let Some(heir) = heir.cloned() else {
            return false;
        };
        for seat in self.seats.values_mut().filter(|s| s.subject == subject) {
            *seat = Seat {
                picked: false,
                ..heir.clone()
            };
        }
        if self.creator == subject {
            self.creator = heir.subject;
        }
        self.time_turn();
        true
    }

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
        !self.waiting && !self.world.is_over() && !(alive && self.seats.contains_key(&active))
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
    /// The battle waits for the group.
    Waiting,
    /// The player is too far from the one they want to join, or in a battle.
    TooFar,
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
            Self::NotYourBattle => write!(f, "only the player who started a battle may do that"),
            Self::NoSuchCharacter(c) => write!(f, "no character of class {c} in this battle"),
            Self::CharacterTaken(c) => {
                write!(f, "character class {c} already claimed by another player")
            }
            Self::AlreadyStarted => write!(f, "the battle has already started"),
            Self::Waiting => write!(f, "the battle waits for the group"),
            Self::TooFar => write!(f, "you are too far away, or in another battle"),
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
            BattleError::AlreadyStarted
            | BattleError::Waiting
            | BattleError::TooFar
            | BattleError::Engaged
            | BattleError::NoRestart => Self::failed_precondition(message),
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
    /// Where the actor publishes each saved state.
    pub view: watch::Sender<Arc<BattleState>>,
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
        actor.schedule_deadline(Duration::ZERO);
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
        if state.waiting {
            return Err(BattleError::Waiting);
        }
        let turn_ends = command == Command::EndTurn;
        let (world, events) = step(state.world.clone(), command);
        if events == [Event::Rejected] {
            return Ok(false);
        }
        self.commit(world, turn_ends, false).await?;
        Ok(true)
    }

    /// Take a character over in a battle that has not started.
    #[message(derive(Clone))]
    pub async fn claim(
        &mut self,
        subject: String,
        player: Player,
        class: ClassId,
        kit: KitSpec,
    ) -> Result<EntityId, BattleError> {
        let mut next = self.args.battle.clone();
        let new = next.state.seats.values().all(|s| s.subject != subject);
        let entity = next.claim(&subject, class, kit)?;
        next.state.introduce(&subject, &player);
        let company = if new && next.state.encounter {
            Company::Joins(&subject)
        } else {
            Company::Same
        };
        self.save(next, true, company).await?;
        Ok(entity)
    }

    /// Stop waiting for the creator's group.
    #[message(derive(Clone))]
    pub async fn begin(&mut self, subject: String) -> Result<(), BattleError> {
        if self.args.battle.state.creator != subject {
            return Err(BattleError::NotYourBattle);
        }
        if !self.args.battle.state.waiting {
            return Ok(());
        }
        self.stop_waiting().await
    }

    /// Take a player out of a battle that others play on. False if nobody
    /// else plays, or it is over. Then nothing changes.
    #[message(derive(Clone))]
    pub async fn leave(&mut self, subject: String) -> Result<bool, BattleError> {
        let mut next = self.args.battle.clone();
        if next.state.world.is_over() || !next.state.leave(&subject) {
            return Ok(false);
        }
        self.save(next, false, Company::Leaves(&subject)).await?;
        Ok(true)
    }

    /// The wait or the turn has taken too long.
    #[message]
    pub async fn time_up(&mut self, deadline: u64) {
        let state = &self.args.battle.state;
        if state.deadline != Some(deadline) || state.world.is_over() {
            return;
        }
        let done = if state.waiting {
            self.stop_waiting().await
        } else {
            let (world, _) = step(state.world.clone(), Command::EndTurn);
            self.commit(world, true, true).await
        };
        match done {
            // The new owner has a timer of its own.
            Ok(()) | Err(BattleError::Moved) => {}
            Err(e) => {
                tracing::warn!(battle = self.args.id, error = %e, "time limit not saved; will retry");
                self.schedule_deadline(RETRY_DELAY);
            }
        }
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
        self.save(next, true, Company::Same).await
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
        let world = ai::play_turn(state.world.clone());
        match self.commit(world, true, false).await {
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
    /// Go on with `world`. `turn_ends` tells that a turn is over, and `absent`
    /// that its player let it pass.
    async fn commit(
        &mut self,
        world: World,
        turn_ends: bool,
        absent: bool,
    ) -> Result<(), BattleError> {
        let mut next = self.args.battle.clone();
        let state = &mut next.state;
        let active = state.world.active_entity;
        if let Some(seat) = state.seats.get_mut(&active) {
            seat.absent = absent;
        }
        state.world = world;
        if turn_ends || state.world.active_entity != active || state.world.is_over() {
            state.time_turn();
        }
        self.save(next, false, Company::Same).await
    }

    async fn stop_waiting(&mut self) -> Result<(), BattleError> {
        let mut next = self.args.battle.clone();
        next.state.waiting = false;
        next.state.time_turn();
        self.save(next, false, Company::Same).await
    }

    /// Make `next` the battle: save it, then publish it and let the server
    /// play. If it cannot be saved, nothing changes.
    async fn save(
        &mut self,
        next: Battle,
        start_changed: bool,
        company: Company<'_>,
    ) -> Result<(), BattleError> {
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
            .save(id, *revision, &next, start_changed, results, company)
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
            Err(StoreError::Engaged) => Err(BattleError::TooFar),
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
        self.args.view.send_replace(Arc::new(battle.state.clone()));
        let timed = self.args.battle.state.deadline;
        self.args.battle = battle;
        self.args.revision = revision;
        self.schedule_server_turn(self.args.ai_pace);
        if self.args.battle.state.deadline != timed {
            self.schedule_deadline(Duration::ZERO);
        }
    }

    /// Wake up when the wait or the turn is over, but not before `at_least` has
    /// passed.
    fn schedule_deadline(&self, at_least: Duration) {
        let state = &self.args.battle.state;
        let (Some(deadline), Some(left)) = (state.deadline, state.time_left()) else {
            return;
        };
        let me = self.me.clone();
        tokio::spawn(async move {
            tokio::time::sleep(left.max(at_least)).await;
            if let Some(me) = me.upgrade() {
                let _ = me.tell(TimeUp { deadline }).await;
            }
        });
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
    use kameo::actor::Spawn as _;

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

    fn together() -> Battle {
        let mut battle = skirmish();
        battle.state.encounter = true;
        battle.state.wait_for_group();
        assert!(battle.state.waiting && !battle.state.server_acts());
        battle.claim("b", MARISA, kit_for_tier(MARISA, 1)).unwrap();
        assert!(!battle.state.waiting, "nobody else can come");
        battle
    }

    #[test]
    fn a_turn_has_a_limit_while_somebody_else_waits() {
        let left = |b: &Battle| b.state.time_left().map(|d| d.as_secs_f64().round() as u64);
        assert_eq!(left(&skirmish()), None);
        let mut battle = together();
        assert_eq!(left(&battle), Some(60));
        battle.state.seats.get_mut(&0).unwrap().absent = true;
        battle.state.time_turn();
        assert_eq!(left(&battle), Some(10));
        battle.state.world.active_entity = 2;
        battle.state.time_turn();
        assert_eq!(left(&battle), None, "the server needs no limit");
    }

    #[test]
    fn who_gives_up_leaves_their_character_to_the_other() {
        let mut battle = together();
        assert!(battle.state.leave("a"));
        assert_eq!(battle.state.creator, "b");
        assert!(battle.state.commands("b", 0) && battle.state.commands("b", 1));
        assert_eq!(battle.state.time_left(), None, "nobody else waits");
        assert!(!battle.state.leave("b"), "the last one");
    }

    #[tokio::test]
    async fn a_turn_nobody_plays_passes() {
        let mut battle = together();
        battle.state.deadline = Some(unix_ms() + 20);
        let (publish, mut view) = watch::channel(Arc::new(battle.state.clone()));
        let store = BattleStore::new(
            None,
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let actor = BattleActor::spawn(BattleArgs {
            id: 1,
            battle,
            revision: 0,
            store,
            ai_pace: Duration::ZERO,
            view: publish,
        });
        let next = view.wait_for(|state| state.world.active_entity == 1);
        let state = next.await.unwrap().clone();
        assert!(state.seats[&0].absent && !state.seats[&1].absent);
        assert!(state.time_left() > Some(ABSENT_LIMIT));
        let (subject, command) = ("b".to_string(), Command::EndTurn);
        let played = actor.ask(Play { subject, command }).await;
        assert!(played.unwrap());
        let next = view.wait_for(|state| state.world.active_entity == 0);
        let state = next.await.unwrap().clone();
        assert!(state.time_left() <= Some(ABSENT_LIMIT), "still away");
    }
}
