//! A battle and its rules around the simulation: who commands whom, whose turn
//! has a limit, who wins what. It is plain data, and `battles` runs it.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hakurei_content::{Item, ItemKind, SPAR_GUEST, SPAR_HOST, SPARRING, sparring_ground};
use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_core::world::World;
use hakurei_core::world::character::{ClassId, is_player_faction};
use hakurei_core::world::types::{EntityId, KitSpec};
use hakurei_gameserver::Room;
use serde::{Deserialize, Serialize};

use crate::accounts::Player;
use crate::lobby::{NewDuel, seed_world};
use crate::ranks::RANKED_WAIT;

/// How long a battle waits for the group of its creator, or for the player they
/// want to spar with.
const WAIT_LIMIT: Duration = Duration::from_secs(60);
/// How long a turn may take while another player waits for it, and how long once
/// its player has let one pass without doing anything. After that, the server
/// may play the turn for them (`stands_in`).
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
    /// Whether the last turn passed without a command of its player.
    #[serde(default)]
    pub absent: bool,
    /// The item that helps this character.
    #[serde(default)]
    pub item: Option<String>,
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
    /// The subject whom the creator asked to spar, if this is such a duel. Then
    /// the two are on opposite sides, and nothing is at stake. It is empty while a
    /// ranked duel waits for anybody.
    #[serde(default)]
    pub sparring: Option<String>,
    /// Whether the duel between two players changes their ratings.
    #[serde(default)]
    pub ranked: bool,
    /// Whether it is over because the other never came.
    #[serde(default)]
    pub called_off: bool,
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

impl Room for Battle {
    const TABLE: &'static str = "battle";
    type Setup = World;
    type State = BattleState;

    fn restore(start: World, state: BattleState) -> Self {
        Self { start, state }
    }

    fn setup(&self) -> &World {
        &self.start
    }

    fn state(&self) -> &BattleState {
        &self.state
    }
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
                    item: None,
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
                sparring: None,
                ranked: false,
                called_off: false,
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

    /// A duel between `host` and `guest`, which waits for the guest to declare a
    /// deck. Until then the character of the guest is only a place.
    pub fn spar(
        host: (&str, &Player),
        guest: (&str, &Player),
        class: ClassId,
        kit: KitSpec,
    ) -> Self {
        Self::one_against_one(host, Some(guest), class, kit)
    }

    /// A ranked duel, in which `host` waits for anybody.
    pub fn ranked(host: (&str, &Player), class: ClassId, kit: KitSpec) -> Self {
        Self::one_against_one(host, None, class, kit)
    }

    fn one_against_one(
        (host, host_seen): (&str, &Player),
        guest: Option<(&str, &Player)>,
        class: ClassId,
        kit: KitSpec,
    ) -> Self {
        let ranked = guest.is_none();
        let (guest, guest_seen) = guest.unzip();
        let guest = guest.unwrap_or_default();
        let mut world = sparring_ground(class, class);
        world.equip(SPAR_HOST, kit);
        let seat = |subject: &str, player: Option<&Player>, picked| Seat {
            subject: subject.to_string(),
            picked,
            player: player.cloned(),
            absent: false,
            item: None,
        };
        let mut state = BattleState {
            scenario: SPARRING.into(),
            creator: host.to_string(),
            story_step: None,
            encounter: false,
            sparring: Some(guest.to_string()),
            ranked,
            called_off: false,
            seats: [
                (SPAR_HOST, seat(host, Some(host_seen), true)),
                (SPAR_GUEST, seat(guest, guest_seen, false)),
            ]
            .into(),
            world: world.clone(),
            level: None,
            waiting: false,
            deadline: None,
        };
        let limit = if ranked { RANKED_WAIT } else { WAIT_LIMIT };
        state.wait_for(limit);
        Self {
            start: world,
            state,
        }
    }

    /// The player who was asked to spar comes, with a character of their choice.
    fn accept(
        &mut self,
        subject: &str,
        class: ClassId,
        kit: KitSpec,
    ) -> Result<EntityId, BattleError> {
        let state = &mut self.state;
        let open = state.ranked && state.creator != subject;
        if !open && state.sparring.as_deref() != Some(subject) {
            return Err(BattleError::NotAsked);
        }
        if state.called_off {
            return Err(BattleError::CalledOff);
        }
        if !state.waiting {
            return Err(BattleError::AlreadyStarted);
        }
        let host = state.world.entities[&SPAR_HOST].clone();
        state.world = sparring_ground(host.class, class);
        state.world.entities.insert(SPAR_HOST, host);
        state.world.equip(SPAR_GUEST, kit);
        self.start = state.world.clone();
        if let Some(seat) = state.seats.get_mut(&SPAR_GUEST) {
            seat.subject = subject.to_string();
            seat.picked = true;
        }
        state.sparring = Some(subject.to_string());
        self.stop_waiting();
        Ok(SPAR_GUEST)
    }

    /// End a duel whose second player never came, without a result.
    pub fn call_off(&mut self) {
        let state = &mut self.state;
        state.called_off = true;
        state.waiting = false;
        state.deadline = None;
        // A draw to everybody who only knows results.
        state.world.mutual_elimination = true;
    }

    /// Give `subject` the character of `class`, carrying `kit`.
    pub fn claim(
        &mut self,
        subject: &str,
        class: ClassId,
        kit: KitSpec,
    ) -> Result<EntityId, BattleError> {
        if self.state.sparring.is_some() {
            return self.accept(subject, class, kit);
        }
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
        if seat.item.is_some() {
            // Another kit would come on top of what the item did.
            return Err(BattleError::ItemUsed);
        }
        *seat = Seat {
            subject: subject.to_string(),
            picked: true,
            player: None,
            absent: false,
            item: None,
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

    /// Let the item that a player brought help their character, once.
    pub fn bring(&mut self, entity: EntityId, item: &Item) {
        let seat = self.state.seats.get_mut(&entity);
        if let (Some(seat), ItemKind::Craft { help, .. }) = (seat, item.kind) {
            seat.item = Some(item.id.to_string());
            help.apply(&mut self.state.world, entity);
            self.start = self.state.world.clone();
        }
    }

    /// Go back to the start, against fresh enemies. The party keeps its kits.
    pub fn restart(&mut self, rules: &NewDuel) {
        if let Some(level) = self.state.level {
            let (_, mut fresh) = seed_world(&self.state.scenario, level, rules);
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
    pub fn wait(&mut self) {
        self.wait_for(WAIT_LIMIT);
    }

    fn wait_for(&mut self, limit: Duration) {
        self.waiting = true;
        self.deadline = Some(unix_ms() + limit.as_millis() as u64);
    }

    /// Whether more than one player plays.
    fn is_shared(&self) -> bool {
        let mut subjects = self.seats.values().map(|seat| &seat.subject);
        let first = subjects.next();
        subjects.any(|subject| Some(subject) != first)
    }

    /// Give the turn that begins its time. Practice takes as long as it likes:
    /// an agent may think for minutes.
    pub fn time_turn(&mut self) {
        let tied = self.encounter || self.sparring.is_some();
        let timed = tied && self.is_shared() && !self.world.is_over();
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

    /// Let the opponent of `subject` win a duel between two players.
    pub fn concede(&mut self, subject: &str) {
        let mut winners = self.seats.iter().filter(|(_, s)| s.subject != subject);
        let winner = winners.find_map(|(id, _)| self.world.entities.get(id));
        self.world.winner = winner.map(|e| e.faction);
        self.deadline = None;
    }

    /// Hand the characters of `subject` to another player. False if there is
    /// none.
    pub fn leave(&mut self, subject: &str) -> bool {
        let heir = self.seats.values().find(|seat| seat.subject != subject);
        let Some(heir) = heir.cloned() else {
            return false;
        };
        for seat in self.seats.values_mut().filter(|s| s.subject == subject) {
            *seat = Seat {
                picked: false,
                item: seat.item.take(),
                ..heir.clone()
            };
        }
        if self.creator == subject {
            self.creator = heir.subject;
        }
        self.time_turn();
        true
    }

    /// Whether the server plays the turn whose time is over, instead of letting it
    /// pass: for somebody who is gone while their partner still plays. It doesn't do
    /// that for an opponent, or win a duel that everybody has left.
    pub fn stands_in(&self) -> bool {
        let Some(gone) = self.seats.get(&self.world.active_entity) else {
            return false;
        };
        let mut seats = self.seats.values();
        let played = seats.any(|seat| seat.subject != gone.subject && !seat.absent);
        gone.absent && played && self.sparring.is_none()
    }

    pub fn commands(&self, subject: &str, entity: EntityId) -> bool {
        self.seats
            .get(&entity)
            .is_some_and(|s| s.subject == subject)
    }

    /// Whether the server, not a player, has to act next. That includes ending
    /// the turn of a character who died as the turn began.
    pub fn server_acts(&self) -> bool {
        let active = self.world.active_entity;
        let alive = self.world.entities.get(&active).is_some_and(|e| e.alive);
        !self.waiting && !self.world.is_over() && !(alive && self.seats.contains_key(&active))
    }

    /// How a finished battle ended for each player in it, ordered by subject.
    /// The player factions fight as one alliance, so they win and lose together.
    pub fn results(&self) -> BTreeMap<String, BattleOutcome> {
        let party = |entity: &EntityId| {
            let entity = self.world.entities.get(entity);
            entity.is_none_or(|e| is_player_faction(e.faction))
        };
        let result = |(entity, seat): (&EntityId, &Seat)| {
            let outcome = match self.world.winner {
                Some(winner) if is_player_faction(winner) == party(entity) => Outcome::Win,
                Some(_) => Outcome::Loss,
                None => Outcome::Draw,
            };
            let outcome = BattleOutcome {
                outcome,
                scenario: self.scenario.clone(),
            };
            (seat.subject.clone(), outcome)
        };
        self.seats.iter().map(result).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattleError {
    NotYourCharacter(EntityId),
    NotYourBattle,
    NoSuchCharacter(ClassId),
    CharacterTaken(ClassId),
    AlreadyStarted,
    /// The battle waits for another player.
    Waiting,
    /// Somebody else was asked to spar.
    NotAsked,
    /// Somebody else waits for a ranked duel already.
    SomebodyWaits,
    /// The one who asked to spar does not wait any more.
    CalledOff,
    /// The player is too far from the one they want to join, or in a battle.
    TooFar,
    /// The player left, or started another battle, at the same moment.
    Engaged,
    NoRestart,
    /// The player has none of the item they want to bring.
    NoItem,
    /// Items are only used when a duel at an encounter starts.
    ItemRefused,
    /// The character has an item already, and keeps their kit.
    ItemUsed,
}

impl std::fmt::Display for BattleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotYourCharacter(e) => write!(f, "entity {e} is not under your command"),
            Self::NotYourBattle => write!(f, "only the player who started a battle may do that"),
            Self::NoSuchCharacter(c) => write!(f, "no character of class {c} in this battle"),
            Self::CharacterTaken(c) => {
                write!(f, "character class {c} already claimed by another player")
            }
            Self::AlreadyStarted => write!(f, "the battle has already started"),
            Self::Waiting => write!(f, "the battle waits for another player"),
            Self::NotAsked => write!(f, "somebody else was asked to this duel"),
            Self::SomebodyWaits => write!(f, "somebody else waits for a duel, try again"),
            Self::CalledOff => write!(f, "they do not wait for you any more"),
            Self::TooFar => write!(f, "you are too far away, or in another battle"),
            Self::Engaged => write!(f, "you are not at the encounter any more"),
            Self::NoRestart => write!(f, "challenge the encounter again instead"),
            Self::NoItem => write!(f, "you have none of that item left"),
            Self::ItemRefused => write!(f, "items only help in duels at an encounter"),
            Self::ItemUsed => write!(f, "this character is ready for the duel"),
        }
    }
}

impl std::error::Error for BattleError {}

impl From<BattleError> for tonic::Status {
    fn from(e: BattleError) -> Self {
        let message = e.to_string();
        match e {
            BattleError::NoSuchCharacter(_) => Self::not_found(message),
            BattleError::NotYourCharacter(_)
            | BattleError::NotYourBattle
            | BattleError::NotAsked => Self::permission_denied(message),
            BattleError::CharacterTaken(_) => Self::already_exists(message),
            BattleError::AlreadyStarted
            | BattleError::NoItem
            | BattleError::ItemRefused
            | BattleError::ItemUsed
            | BattleError::Waiting
            | BattleError::CalledOff
            | BattleError::SomebodyWaits
            | BattleError::TooFar
            | BattleError::Engaged
            | BattleError::NoRestart => Self::failed_precondition(message),
        }
    }
}

impl Battle {
    /// Go on with `world`. `turn_ends` tells that a turn is over, and `absent`
    /// that its player let it pass. Returns the results if this ends the battle.
    pub fn advance(
        &mut self,
        world: World,
        turn_ends: bool,
        absent: bool,
    ) -> Option<BTreeMap<String, BattleOutcome>> {
        let state = &mut self.state;
        let active = state.world.active_entity;
        let mut returns = false;
        if let Some(seat) = state.seats.get_mut(&active) {
            returns = seat.absent && !absent;
            seat.absent = absent;
        }
        let ends = world.is_over() && !state.world.is_over();
        state.world = world;
        // Whoever comes back has the whole time of a turn again.
        if turn_ends || returns || state.world.active_entity != active || state.world.is_over() {
            state.time_turn();
        }
        ends.then(|| state.results())
    }

    pub fn stop_waiting(&mut self) {
        self.state.waiting = false;
        self.state.time_turn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::sim::kit_for_tier;
    use hakurei_core::world::{Command, MARISA, REIMU, ai, step};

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
        let losses = |n| NewDuel {
            losses: [("skirmish".to_string(), n)].into(),
            counters: true,
            scripts: true,
        };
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
        battle.state.wait();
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
    fn the_server_stands_in_for_a_partner_who_is_gone() {
        let left = |b: &Battle| b.state.time_left().map(|d| d.as_secs_f64().round() as u64);
        let mut battle = together();
        let passed = |b: &Battle| step(b.state.world.clone(), Command::EndTurn).0;
        assert!(!battle.state.stands_in(), "they may only be thinking");
        let world = passed(&battle);
        battle.advance(world, true, true);
        battle.state.world.active_entity = 0;
        battle.state.time_turn();
        assert!(battle.state.stands_in());
        assert_eq!(left(&battle), Some(10));
        // Any command brings them back, with a whole turn.
        let world = battle.state.world.clone();
        battle.advance(world, false, false);
        assert!(!battle.state.stands_in());
        assert_eq!(left(&battle), Some(60));

        battle.state.seats.get_mut(&0).unwrap().absent = true;
        assert!(battle.state.stands_in());
        battle.state.seats.get_mut(&1).unwrap().absent = true;
        assert!(!battle.state.stands_in(), "everybody is gone");
        battle.state.seats.get_mut(&1).unwrap().absent = false;
        battle.state.sparring = Some("b".into());
        assert!(!battle.state.stands_in(), "nobody plays for an opponent");
    }

    #[test]
    fn two_players_spar_on_opposite_sides() {
        let seen = |number| Player {
            number,
            name: "x".into(),
        };
        let (a, b) = (seen(1), seen(2));
        let kit = || kit_for_tier(MARISA, 3);
        let mut battle = Battle::spar(("a", &a), ("b", &b), MARISA, kit());
        assert!(battle.state.waiting && !battle.state.server_acts());
        let mut declined = battle.clone();
        declined.call_off();
        assert!(declined.state.world.is_over());
        assert_eq!(
            declined.claim("b", REIMU, kit()),
            Err(BattleError::CalledOff)
        );

        assert_eq!(battle.claim("c", REIMU, kit()), Err(BattleError::NotAsked));
        assert_eq!(battle.claim("a", REIMU, kit()), Err(BattleError::NotAsked));
        // Both may play the same character.
        assert_eq!(battle.claim("b", MARISA, kit()), Ok(SPAR_GUEST));
        assert_eq!(
            battle.claim("b", REIMU, kit()),
            Err(BattleError::AlreadyStarted)
        );
        let state = &mut battle.state;
        assert!(state.commands("b", state.world.active_entity));
        assert!(state.time_left() > Some(ABSENT_LIMIT) && !state.server_acts());

        state.concede("a");
        assert!(state.world.is_over());
        let results = state.results();
        assert_eq!(results["a"].outcome, Outcome::Loss);
        assert_eq!(results["b"].outcome, Outcome::Win);
    }

    #[test]
    fn a_ranked_duel_waits_for_anybody_else() {
        let seen = Player {
            number: 1,
            name: "x".into(),
        };
        let kit = || kit_for_tier(MARISA, 3);
        let mut battle = Battle::ranked(("a", &seen), MARISA, kit());
        assert!(battle.state.waiting && battle.state.time_left() > Some(WAIT_LIMIT));
        assert_eq!(battle.claim("a", REIMU, kit()), Err(BattleError::NotAsked));
        assert_eq!(battle.claim("b", REIMU, kit()), Ok(SPAR_GUEST));
        assert!(battle.state.commands("b", SPAR_GUEST) && !battle.state.waiting);
        let late = battle.claim("c", REIMU, kit());
        assert_eq!(late, Err(BattleError::AlreadyStarted));
        battle.state.concede("b");
        assert_eq!(battle.state.results()["a"].outcome, Outcome::Win);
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
}
