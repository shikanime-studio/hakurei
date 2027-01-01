//! LobbyService: identity-aware session + roster RPCs (issue #20).
//!
//! `GetSession` surfaces the caller's verified subject, `ListCharacters` drives
//! the client roster from the server, and `SelectCharacter` starts or joins a
//! battle with the caller's own level, deck and build.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use hakurei_content::story::{current_step, story_fight};
use hakurei_content::{ItemKind, PlaceKind, RANKED_LEVEL, SPAR_HOST, ZoneRole, catalog, find_item};
use hakurei_core::progression::{
    apply_spell_points, easing_steps, milestone_budget_bonus, resolve_declared_kit,
    spell_point_allowance,
};
use hakurei_core::world::character::{ClassId, is_player_faction, spellcards_for_class};
use hakurei_core::world::types::KitSpec;
use hakurei_core::world::{MARISA, REIMU, World, chebyshev};
use hakurei_gameserver::RoomError;
use tonic::{Code, Request, Response, Status};

use crate::accounts::{AccountStore, Player};
use crate::auth;
use crate::battle::{Battle, BattleError};
use crate::battles::{Battles, Claim, Decline, Effect};
use crate::cluster::{self, Cluster};
use crate::features::Features;
use crate::groups::GroupStore;
use crate::locations::{LocationStore, SIGHT, Spot, Standing};
use crate::ranks::RankStore;
use crate::sheet::{CharacterSheet, SheetStore};
use crate::social::{Post, SocialServiceImpl};
use crate::story::StoryStore;
use crate::world::lobby_service_client::LobbyServiceClient;
use crate::world::lobby_service_server::LobbyService;
use crate::world::social_event::Event;
use crate::world::{
    CharacterInfo, DeclineSparRequest, DeclineSparResponse, Feature, GetProgressRequest,
    GetProgressResponse, GetSessionRequest, GetSessionResponse, GroupChanged,
    ListCharactersRequest, ListCharactersResponse, SelectCharacterRequest, SelectCharacterResponse,
    SocialEvent, SparAsked,
};

/// The playable roster the server advertises.
const ROSTER: &[(ClassId, &str)] = &[(REIMU, "Reimu"), (MARISA, "Marisa")];

/// Most points a build can put into one card.
const SPELL_POINT_CAP: u32 = 5;

/// How often to look again for a ranked duel after somebody else was faster.
const RANKED_TRIES: u32 = 6;
/// How much longer to wait before each new try. A battle that is just moving to
/// another server is there again by then.
const RANKED_PAUSE: Duration = Duration::from_millis(50);

#[derive(Clone)]
pub struct LobbyServiceImpl {
    pub battles: Battles,
    pub cluster: Cluster,
    pub sheets: SheetStore,
    pub accounts: AccountStore,
    /// Battles take their scenario from the encounter the player stands at.
    pub locations: LocationStore,
    /// Unless the story asks for a certain duel there.
    pub story: StoryStore,
    /// The scenario for players who stand anywhere else. Without one, battles
    /// only start at encounters, so that towns are safe.
    pub practice_scenario: Option<String>,
    pub groups: GroupStore,
    pub post: Post,
    pub features: Features,
    /// Who may reach whom.
    pub social: SocialServiceImpl,
    pub ranks: RankStore,
}

impl LobbyServiceImpl {
    /// The others of a player's group who could join them in a battle.
    async fn free_company(&self, player: i64) -> Result<Vec<i64>, sqlx::Error> {
        let mut free = Vec::new();
        if !self.locations.knows_battles() {
            return Ok(free);
        }
        let mut members = self.groups.members(player).await?;
        members.retain(|member| *member != player);
        for (subject, member) in self.accounts.by_number(&members).await? {
            let here = self.locations.present(&subject).await?;
            if here && self.locations.load(&subject).await?.battle.is_none() {
                free.push(member.number);
            }
        }
        Ok(free)
    }

    /// Whom `player` asks to spar, if the two may do that here and now.
    async fn opponent(
        &self,
        host: &Player,
        at: &Standing,
        number: u64,
    ) -> Result<(String, Player), Status> {
        let refused = |why: String| Err(Status::failed_precondition(why));
        if !self.locations.knows_battles() {
            return refused("this server has no duels between players".into());
        }
        if number as i64 == host.number {
            return Err(Status::invalid_argument("you cannot spar with yourself"));
        }
        let found = self.accounts.by_number(&[number as i64]).await;
        let (subject, guest) = found
            .map_err(storage_failed)?
            .pop()
            .ok_or_else(|| Status::not_found("there is no such player"))?;
        let there = self.locations.present_among(std::slice::from_ref(&subject));
        let there = there.await.map_err(storage_failed)?.remove(&subject);
        let near = there.filter(|t| chebyshev(t.spot.cell, at.spot.cell) <= SIGHT as u32);
        let Some(near) = near else {
            return refused(format!("{} is too far away", guest.name));
        };
        if near.battle.is_some() {
            return refused(format!("{} is in a duel already", guest.name));
        }
        let peaceful = |spot: &Spot| spot.zone.role == ZoneRole::Hub;
        if peaceful(&at.spot) || peaceful(&near.spot) {
            return refused("nobody fights at the shrine or in the village".into());
        }
        Ok((subject, guest))
    }

    /// Ask a player to spar, and wait for them in a new battle.
    async fn ask_to_spar(
        &self,
        (subject, host): (&str, &Player),
        at: Standing,
        guest: u64,
        class: ClassId,
        kit: KitSpec,
    ) -> Result<(u32, u64), Status> {
        self.social.patience.spend(host.number, Instant::now())?;
        let (guest_subject, guest) = self.opponent(host, &at, guest).await?;
        let reaches = self.social.reaches(host, &guest).await?;
        let battle = Battle::spar((subject, host), (&guest_subject, &guest), class, kit);
        let started = Effect::Started(at.spot, None);
        let id = self.battles.create(battle, Some(started)).await?;
        // Otherwise nobody answers, like somebody who is not looking.
        if reaches {
            let asked = Event::SparAsked(SparAsked {
                by: Some(host.clone().into()),
                battle_id: id,
            });
            self.social.tell(vec![guest.number], asked).await;
        }
        Ok((SPAR_HOST, id))
    }

    /// Join whoever waits for a ranked duel, or wait in a new battle.
    async fn play_ranked(
        &self,
        request: Request<SelectCharacterRequest>,
    ) -> Result<Response<SelectCharacterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        self.features
            .require(Feature::RankedDuels, &subject)
            .await?;
        if !self.locations.knows_battles() {
            let why = "this server has no duels between players";
            return Err(Status::failed_precondition(why));
        }
        if request.get_ref().spar_with.is_some() {
            return Err(Status::invalid_argument("a ranked duel is with anybody"));
        }
        if !request.get_ref().item.is_empty() {
            return Err(BattleError::ItemRefused.into());
        }
        let player = self.accounts.get_or_create(&subject).await;
        let player = player.map_err(storage_failed)?;
        let standing = self.locations.load(&subject).await;
        let standing = standing.map_err(storage_failed)?;
        if standing.battle.is_some() {
            return Err(Status::failed_precondition("finish your battle first"));
        }
        let (metadata, extensions, message) = request.into_parts();
        // Everybody has the same level, and no points.
        let even = CharacterSheet {
            level: RANKED_LEVEL,
            ..Default::default()
        };
        let kit = resolve_deck(&even, message.class, &message.declared_cards)?;
        let waits = async || {
            let waits = self.ranks.waiting(player.number).await;
            waits.map_err(storage_failed)
        };
        if let Some(id) = message.battle_id {
            // Nobody picks their opponent.
            if waits().await? != Some(id) {
                return Err(BattleError::NotAsked.into());
            }
            let claim = Claim {
                subject,
                player,
                class: message.class,
                kit,
                item: None,
                ranked: true,
            };
            let entity = self.battles.ask(id, claim).await?;
            return Ok(Response::new(SelectCharacterResponse {
                entity,
                battle_id: id,
            }));
        }
        let mut refused = None;
        for before in 0..RANKED_TRIES {
            tokio::time::sleep(RANKED_PAUSE * before).await;
            if let Some(id) = waits().await? {
                let message = SelectCharacterRequest {
                    battle_id: Some(id),
                    ..message.clone()
                };
                let (metadata, extensions) = (metadata.clone(), extensions.clone());
                let join = Request::from_parts(metadata, extensions, message);
                match self.select_character(join).await {
                    Err(e)
                        if matches!(
                            e.code(),
                            Code::FailedPrecondition | Code::PermissionDenied | Code::Unavailable
                        ) =>
                    {
                        refused = Some(e);
                    }
                    joined => return joined,
                }
                continue;
            }
            let host = (subject.as_str(), &player);
            let battle = Battle::ranked(host, message.class, kit.clone());
            let started = Effect::Started(standing.spot, None);
            match self.battles.create(battle, Some(started)).await {
                Ok(battle_id) => {
                    return Ok(Response::new(SelectCharacterResponse {
                        entity: SPAR_HOST,
                        battle_id,
                    }));
                }
                Err(RoomError::Refused(BattleError::SomebodyWaits)) => {
                    refused = Some(BattleError::SomebodyWaits.into());
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(refused.unwrap_or_else(|| BattleError::SomebodyWaits.into()))
    }

    /// Let players look at their group, where they see the battle that waits
    /// for them. Their clients also look now and then without this.
    async fn call(&self, players: Vec<i64>) {
        if players.is_empty() {
            return;
        }
        let event = SocialEvent {
            event: Some(Event::GroupChanged(GroupChanged {})),
        };
        if let Err(e) = self.post.send(players, &event).await {
            tracing::warn!(error = %e, "the group was not called");
        }
    }
}

fn storage_failed(e: sqlx::Error) -> Status {
    tracing::error!(error = %e, "lobby storage failed");
    Status::unavailable("storage failed, try again")
}

#[async_trait::async_trait]
impl LobbyService for LobbyServiceImpl {
    async fn get_session(
        &self,
        request: Request<GetSessionRequest>,
    ) -> Result<Response<GetSessionResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let display_name = subject.clone();
        Ok(Response::new(GetSessionResponse {
            subject,
            display_name,
        }))
    }

    async fn list_characters(
        &self,
        request: Request<ListCharactersRequest>,
    ) -> Result<Response<ListCharactersResponse>, Status> {
        let caller = auth::require_subject(&request)?;
        let mut taken = Vec::new();
        if let Some(id) = request.get_ref().battle_id {
            if let Some(peer) = self.cluster.peer_for(id, &request)? {
                return cluster::answer(
                    LobbyServiceClient::new(peer.channel())
                        .list_characters(cluster::forward(request))
                        .await,
                );
            }
            let view = self.battles.view(id).await?;
            let battle = view.state.borrow();
            taken = battle
                .seats
                .iter()
                .filter(|(_, seat)| seat.picked && seat.subject != caller)
                .filter_map(|(entity, _)| battle.world.entities.get(entity).map(|e| e.class))
                .collect();
        }
        let characters = ROSTER
            .iter()
            .map(|(class, name)| CharacterInfo {
                class: *class,
                name: name.to_string(),
                taken: taken.contains(class),
            })
            .collect();
        Ok(Response::new(ListCharactersResponse { characters }))
    }

    async fn select_character(
        &self,
        request: Request<SelectCharacterRequest>,
    ) -> Result<Response<SelectCharacterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        if let Some(id) = request.get_ref().battle_id
            && let Some(peer) = self.cluster.peer_for(id, &request)?
        {
            return cluster::answer(
                LobbyServiceClient::new(peer.channel())
                    .select_character(cluster::forward(request))
                    .await,
            );
        }
        if request.get_ref().ranked {
            return self.play_ranked(request).await;
        }
        let req = request.into_inner();
        let feature = match (req.battle_id, req.spar_with) {
            (Some(id), _) => match self.battles.view(id).await?.state.borrow().sparring {
                Some(_) => Feature::Sparring,
                None => Feature::SharedDuels,
            },
            (None, Some(_)) => Feature::Sparring,
            (None, None) => Feature::Duels,
        };
        self.features.require(feature, &subject).await?;
        // The sheet, and the XP this battle will earn, need the account.
        let player = self
            .accounts
            .get_or_create(&subject)
            .await
            .map_err(storage_failed)?;
        let mut sheet = self.sheets.load(&subject).await.map_err(storage_failed)?;
        if !req.spell_points.is_empty() {
            self.features
                .require(Feature::SpellPoints, &subject)
                .await?;
        } else if !self.features.is_on(Feature::SpellPoints, &subject).await {
            sheet.spell_points.clear();
        }
        let deck = resolve_deck(&sheet, req.class, &req.declared_cards)?;
        // Remember an authored build for the next battle.
        let authored = if req.spell_points.is_empty() {
            None
        } else {
            Some(named_build(&deck, sheet.level, &req.spell_points)?)
        };
        let item = match req.item.as_str() {
            "" => None,
            id => {
                self.features.require(Feature::Crafting, &subject).await?;
                let item = find_item(id).filter(|i| matches!(i.kind, ItemKind::Craft { .. }));
                Some(item.ok_or_else(|| Status::invalid_argument("that does not help in a duel"))?)
            }
        };
        let kit = with_build(deck, authored.as_ref().unwrap_or(&sheet.spell_points));

        let (entity, battle_id) = match req.battle_id {
            Some(id) => {
                let claim = Claim {
                    subject: subject.clone(),
                    player,
                    class: req.class,
                    kit,
                    item,
                    ranked: false,
                };
                (self.battles.ask(id, claim).await?, id)
            }
            None => {
                let standing = self
                    .locations
                    .load(&subject)
                    .await
                    .map_err(storage_failed)?;
                if standing.battle.is_some() {
                    return Err(Status::failed_precondition("finish your battle first"));
                }
                if let Some(guest) = req.spar_with {
                    if item.is_some() {
                        return Err(BattleError::ItemRefused.into());
                    }
                    let host = (subject.as_str(), &player);
                    let asked = self.ask_to_spar(host, standing, guest, req.class, kit);
                    let (entity, battle_id) = asked.await?;
                    return Ok(Response::new(SelectCharacterResponse { entity, battle_id }));
                }
                let finished = self
                    .story
                    .finished(&subject)
                    .await
                    .map_err(storage_failed)?;
                let place = standing.spot.place();
                let tells = self.features.is_on(Feature::Story, &subject).await;
                let step = current_step(finished.as_deref());
                let tells = tells
                    && (step.is_none_or(|s| !catalog().is_packed(s.id))
                        || self.features.is_on(Feature::ContentPacks, &subject).await);
                let story_duel = place
                    .filter(|_| tells)
                    .and_then(|p| story_fight(finished.as_deref(), p.id));
                let (scenario, at) = match (story_duel, place.map(|p| p.kind)) {
                    (Some(scenario), _) | (_, Some(PlaceKind::Encounter { scenario })) => {
                        (scenario, Some(standing.spot))
                    }
                    _ => {
                        let practice = self.practice_scenario.as_deref().ok_or_else(|| {
                            Status::failed_precondition("there is nobody to fight here")
                        })?;
                        (practice, None)
                    }
                };
                if catalog().is_packed(scenario) {
                    self.features
                        .require(Feature::ContentPacks, &subject)
                        .await?;
                }
                let losses = std::mem::take(&mut sheet.losses);
                let rules = NewDuel::read(&self.features, &subject, losses).await;
                let (scenario, mut world) = seed_world(scenario, sheet.level, &rules);
                equip_party(&mut world, &sheet)?;
                let (mut battle, entity) = Battle::new(scenario, world, &subject, req.class, kit)?;
                battle.state.level = Some(sheet.level);
                battle.state.story_step = story_duel.and(step).map(|s| s.id.to_string());
                battle.state.introduce(&subject, &player);
                battle.state.encounter = at.is_some();
                if let Some(item) = item {
                    if at.is_none() {
                        return Err(BattleError::ItemRefused.into());
                    }
                    battle.bring(entity, item);
                }
                let shared = self.features.is_on(Feature::SharedDuels, &subject);
                let called = if req.with_group && at.is_some() && shared.await {
                    self.free_company(player.number)
                        .await
                        .map_err(storage_failed)?
                } else {
                    Vec::new()
                };
                if !called.is_empty() {
                    battle.state.wait();
                }
                let id = self
                    .battles
                    .create(battle, at.map(|at| Effect::Started(at, item)))
                    .await?;
                self.call(called).await;
                (entity, id)
            }
        };
        if let Some(build) = authored {
            self.sheets
                .save_build(&subject, &card_names(req.class), &build)
                .await
                .map_err(storage_failed)?;
        }
        Ok(Response::new(SelectCharacterResponse { entity, battle_id }))
    }

    async fn decline_spar(
        &self,
        request: Request<DeclineSparRequest>,
    ) -> Result<Response<DeclineSparResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let battle_id = request.get_ref().battle_id;
        if let Some(peer) = self.cluster.peer_for(battle_id, &request)? {
            return cluster::answer(
                LobbyServiceClient::new(peer.channel())
                    .decline_spar(cluster::forward(request))
                    .await,
            );
        }
        self.battles.ask(battle_id, Decline { subject }).await?;
        Ok(Response::new(DeclineSparResponse {}))
    }

    async fn get_progress(
        &self,
        request: Request<GetProgressRequest>,
    ) -> Result<Response<GetProgressResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let sheet = self.sheets.load(&subject).await.map_err(storage_failed)?;
        Ok(Response::new(GetProgressResponse {
            xp: sheet.xp,
            level: sheet.level,
            spell_points: sheet.spell_points,
        }))
    }
}

/// The cards a player declared for `class`, as many as their level allows, and
/// the budgets of that level. A bad declaration is an error, never a silently
/// different kit (#401).
fn resolve_deck(
    sheet: &CharacterSheet,
    class: ClassId,
    declared_cards: &[String],
) -> Result<KitSpec, Status> {
    let mut kit = resolve_declared_kit(class, sheet.kit_tier(), declared_cards).map_err(|e| {
        let full = card_names(class);
        Status::invalid_argument(format!("declared_cards: {e}; full class kit: {full:?}"))
    })?;
    let (ap, mp) = milestone_budget_bonus(sheet.level);
    kit.budgets = (kit.budgets.0 + ap, kit.budgets.1 + mp);
    Ok(kit)
}

fn card_names(class: ClassId) -> Vec<String> {
    spellcards_for_class(class)
        .into_iter()
        .map(|c| c.name.into_owned())
        .collect()
}

/// Check an authored build, which names cards by their place in the deck, and
/// turn it into one by card name, which stays true when the deck changes (#317).
fn named_build(
    deck: &KitSpec,
    level: u32,
    spell_points: &HashMap<u32, u32>,
) -> Result<HashMap<String, u32>, Status> {
    let cards = deck.spellcards.len();
    let mut build = HashMap::new();
    for (&index, &points) in spell_points {
        match deck.spellcards.get(index as usize) {
            Some(card) if points <= SPELL_POINT_CAP => {
                build.insert(card.name.to_string(), points);
            }
            _ => {
                return Err(Status::invalid_argument(format!(
                    "spell_points: key {index} value {points} is outside the resolved deck \
                     ({cards} cards, point cap {SPELL_POINT_CAP})"
                )));
            }
        }
    }
    let (spent, allowance) = (build.values().sum::<u32>(), spell_point_allowance(level));
    if spent > allowance {
        return Err(Status::invalid_argument(format!(
            "spell_points: {spent} points spent, level {level} has {allowance}"
        )));
    }
    Ok(build)
}

/// Raise the cards in `deck` that `build` puts points into.
fn with_build(deck: KitSpec, build: &HashMap<String, u32>) -> KitSpec {
    let points = (0..)
        .zip(&deck.spellcards)
        .filter_map(|(i, card)| Some((i, *build.get(card.name.as_ref())?)))
        .collect();
    apply_spell_points(deck, &points)
}

/// Give every player character the kit of the player's level. The one they pick
/// then gets their declared deck; the others must not be stronger than it.
fn equip_party(world: &mut World, sheet: &CharacterSheet) -> Result<(), Status> {
    let party: Vec<_> = world
        .entities
        .values()
        .filter(|e| is_player_faction(e.faction))
        .map(|e| (e.id, e.class))
        .collect();
    for (id, class) in party {
        let deck = resolve_deck(sheet, class, &[])?;
        world.equip(id, with_build(deck, &sheet.spell_points));
    }
    Ok(())
}

/// What a new duel depends on besides the player's level.
#[derive(Debug, Clone)]
pub struct NewDuel {
    /// The player's recent losses by scenario. They make its enemies easier.
    pub losses: HashMap<String, u32>,
    /// Whether bosses answer heavy damage with a card.
    pub counters: bool,
    /// Whether opponents follow the scripts of their pack.
    pub scripts: bool,
}

impl NewDuel {
    /// The rules that are switched on for a player with these `losses`.
    pub async fn read(features: &Features, subject: &str, losses: HashMap<String, u32>) -> Self {
        let eased = features.is_on(Feature::EnemyEasing, subject).await;
        Self {
            losses: if eased { losses } else { HashMap::new() },
            counters: features.is_on(Feature::BossCounters, subject).await,
            scripts: features.is_on(Feature::BossScripts, subject).await,
        }
    }
}

/// A fresh world for a scenario, with enemies scaled to the player's level
/// (#364). Unknown names fall back to the skirmish.
pub(crate) fn seed_world(name: &str, level: u32, rules: &NewDuel) -> (&'static str, World) {
    let scenario = hakurei_content::find_scenario(name);
    let mut world = scenario
        .build()
        .unwrap_or_else(|e| panic!("shipped scenario is invalid: {e}"));
    hakurei_content::attach_boss_phases(&mut world, 3);
    let losses = rules.losses.get(scenario.name).copied().unwrap_or(0);
    let steps = easing_steps(losses);
    hakurei_content::apply_enemy_scaling(&mut world, level, steps, scenario.name);
    for entity in world.entities.values_mut() {
        if !rules.counters {
            entity.counter = None;
        }
        if !rules.scripts {
            entity.script = None;
        }
    }
    (scenario.name, world)
}
