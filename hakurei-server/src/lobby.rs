//! LobbyService: identity-aware session + roster RPCs (issue #20).
//!
//! `GetSession` surfaces the caller's verified subject, `ListCharacters` drives
//! the client roster from the server, and `SelectCharacter` starts or joins a
//! battle with the caller's own level, deck and build.

use std::collections::HashMap;

use hakurei_content::PlaceKind;
use hakurei_content::story::{current_step, story_fight};
use hakurei_core::progression::{
    apply_spell_points, enemy_tier_for_level, milestone_budget_bonus, resolve_declared_kit,
};
use hakurei_core::world::character::{ClassId, spellcards_for_class};
use hakurei_core::world::types::KitSpec;
use hakurei_core::world::{MARISA, REIMU, World};
use tonic::{Request, Response, Status};

use crate::accounts::AccountStore;
use crate::auth;
use crate::battle::Battle;
use crate::battles::Battles;
use crate::cluster::{self, Cluster};
use crate::locations::LocationStore;
use crate::sheet::{CharacterSheet, SheetStore};
use crate::story::StoryStore;
use crate::world::lobby_service_server::LobbyService;
use crate::world::{
    CharacterInfo, GetProgressRequest, GetProgressResponse, GetSessionRequest, GetSessionResponse,
    ListCharactersRequest, ListCharactersResponse, SelectCharacterRequest, SelectCharacterResponse,
};

/// The playable roster the server advertises.
const ROSTER: &[(ClassId, &str)] = &[(REIMU, "Reimu"), (MARISA, "Marisa")];

/// Most points a build can put into one card.
const SPELL_POINT_CAP: u32 = 5;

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
                    peer.lobby()
                        .list_characters(cluster::forward(request))
                        .await,
                );
            }
            let seats = self.battles.seats(id).await?;
            let view = self.battles.view(id).await?;
            let world = view.world.borrow();
            taken = seats
                .iter()
                .filter(|(_, seat)| seat.picked && seat.subject != caller)
                .filter_map(|(entity, _)| world.entities.get(entity).map(|e| e.class))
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
                peer.lobby()
                    .select_character(cluster::forward(request))
                    .await,
            );
        }
        let req = request.into_inner();
        // The sheet, and the XP this battle will earn, need the account.
        self.accounts
            .get_or_create(&subject)
            .await
            .map_err(storage_failed)?;
        let sheet = self.sheets.load(&subject).await.map_err(storage_failed)?;
        let kit = loadout(&sheet, req.class, &req.declared_cards, &req.spell_points)?;

        let (entity, battle_id) = match req.battle_id {
            Some(id) => {
                let entity = self
                    .battles
                    .claim(id, subject.clone(), req.class, kit)
                    .await?;
                (entity, id)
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
                let finished = self
                    .story
                    .finished(&subject)
                    .await
                    .map_err(storage_failed)?;
                let place = standing.spot.place();
                let story_duel = place.and_then(|p| story_fight(finished.as_deref(), p.id));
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
                let (scenario, world) = seed_world(scenario, sheet.level);
                let (mut battle, entity) = Battle::new(scenario, world, &subject, req.class, kit)?;
                battle.state.story_step = story_duel
                    .and(current_step(finished.as_deref()))
                    .map(|s| s.id.to_string());
                (entity, self.battles.create(battle, at).await?)
            }
        };
        // Remember an authored build for the next battle.
        if !req.spell_points.is_empty() {
            self.sheets
                .save_build(&subject, &req.spell_points)
                .await
                .map_err(storage_failed)?;
        }
        Ok(Response::new(SelectCharacterResponse { entity, battle_id }))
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
        }))
    }
}

/// The kit a player brings: the cards they declared, widened by their level and
/// raised by their spell points. A bad declaration is an error, never a
/// silently different kit (#401, #317).
fn loadout(
    sheet: &CharacterSheet,
    class: ClassId,
    declared_cards: &[String],
    spell_points: &HashMap<u32, u32>,
) -> Result<KitSpec, Status> {
    let mut kit = resolve_declared_kit(class, sheet.kit_tier(), declared_cards).map_err(|e| {
        let full: Vec<_> = spellcards_for_class(class)
            .into_iter()
            .map(|c| c.name)
            .collect();
        Status::invalid_argument(format!("declared_cards: {e}; full class kit: {full:?}"))
    })?;
    let (ap, mp) = milestone_budget_bonus(sheet.level);
    kit.budgets = (kit.budgets.0 + ap, kit.budgets.1 + mp);
    if spell_points.is_empty() {
        return Ok(apply_spell_points(kit, &sheet.spell_points));
    }
    let cards = kit.spellcards.len();
    for (&card, &points) in spell_points {
        if card as usize >= cards || points > SPELL_POINT_CAP {
            return Err(Status::invalid_argument(format!(
                "spell_points: key {card} value {points} is outside the resolved deck \
                 ({cards} cards, point cap {SPELL_POINT_CAP})"
            )));
        }
    }
    Ok(apply_spell_points(kit, spell_points))
}

/// A fresh world for a scenario, with enemies scaled to the player's level
/// (#364). Unknown names fall back to the skirmish.
fn seed_world(name: &str, level: u32) -> (&'static str, World) {
    let scenario = hakurei_content::find_scenario(name);
    let mut world = scenario
        .build()
        .unwrap_or_else(|e| panic!("shipped scenario is invalid: {e}"));
    hakurei_content::attach_boss_phases(&mut world, 3);
    let tier = enemy_tier_for_level(level);
    hakurei_content::apply_enemy_tier_scaling(&mut world, tier, scenario.name);
    (scenario.name, world)
}
