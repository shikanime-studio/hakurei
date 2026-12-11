//! LobbyService: identity-aware session + roster RPCs (issue #20).
//!
//! Complements the ownership registry (#15): `GetSession` surfaces the
//! caller's verified subject, `ListCharacters` drives the client roster from
//! the server (instead of a hardcoded client list), and `SelectCharacter`
//! binds the caller's subject to a player entity so `Apply` can be authorized
//! per-owner.

use kameo::actor::ActorRef;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::world::lobby_service_server::LobbyService;
use crate::world::{
    CharacterInfo, GetProgressRequest, GetProgressResponse, GetSessionRequest, GetSessionResponse,
    ListCharactersRequest, ListCharactersResponse, SelectCharacterRequest, SelectCharacterResponse,
};
use hakurei_core::world::actor::{OwnerOf, SetOwner, Snapshot, WorldActor};
use hakurei_core::world::ownership::Owner;
use hakurei_core::world::{MARISA, REIMU};

/// The playable roster the server advertises. Youkai Mountain is the AI
/// faction, so its characters are not offered to players.
const ROSTER: &[(u32, &str)] = &[(REIMU, "Reimu"), (MARISA, "Marisa")];

#[derive(Clone)]
pub struct LobbyServiceImpl {
    pub actor: ActorRef<WorldActor>,
    /// #84: when present, `SelectCharacter` spawns a fresh battle instance
    /// through the registry and returns its id; `None` keeps the legacy
    /// shared-world join path.
    pub registry: Option<crate::battle_registry::BattleRegistry>,
    /// #79: shared progression store (same Arc as the world service's).
    pub progression:
        Option<std::sync::Arc<tokio::sync::Mutex<hakurei_core::progression::ProgressionStore>>>,
    /// #79 slice 2: durable sheet store (pg when configured).
    pub sheets: Option<crate::sheet::SheetStore>,
    /// Shared overworld positions: battles seed from the zone the player
    /// is standing in (exploration), falling back to the boot scenario.
    pub positions:
        Option<std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>>,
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
        let snap = self
            .actor
            .ask(Snapshot)
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        // Resolve current owners once (issue #15 registry) so we can mark
        // foreign-claimed characters without awaiting inside the roster loop.
        let mut owners: std::collections::HashMap<u32, Owner> = std::collections::HashMap::new();
        for e in &snap.entities {
            if let Ok(owner) = self.actor.ask(OwnerOf { entity: e.id }).await {
                owners.insert(e.id, owner);
            }
        }
        // Build the roster, marking each character "taken" if a DIFFERENT
        // subject already owns an entity of its class. The caller's own claim
        // stays available (re-select is allowed) — only a foreign claim blocks.
        let mut characters = Vec::with_capacity(ROSTER.len());
        for (class, name) in ROSTER {
            let taken = snap.entities.iter().filter(|e| e.class == *class).any(|e| {
                matches!(
                    owners.get(&e.id),
                    Some(Owner::Subject(owner)) if owner != &caller
                )
            });
            characters.push(CharacterInfo {
                class: *class,
                name: name.to_string(),
                taken,
            });
        }
        Ok(Response::new(ListCharactersResponse { characters }))
    }

    async fn select_character(
        &self,
        request: Request<SelectCharacterRequest>,
    ) -> Result<Response<SelectCharacterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let req = request.into_inner();
        let snap = self
            .actor
            .ask(Snapshot)
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        // A player entity of the requested class, still unclaimed by a foreign
        // subject (issue #104: the second client joins from the remainder).
        let entity = snap
            .entities
            .iter()
            .find(|e| e.class == req.class)
            .map(|e| e.id)
            .ok_or_else(|| Status::not_found(format!("no character of class {}", req.class)))?;
        // Reject double-claim: if a DIFFERENT subject already owns this entity,
        // the joining client must pick a free character.
        if let Ok(Owner::Subject(ref owner)) = self.actor.ask(OwnerOf { entity }).await {
            if owner != &subject {
                return Err(Status::already_exists(format!(
                    "character class {} already claimed by another player",
                    req.class
                )));
            }
        }
        let subject_ref = subject.clone();
        self.actor
            .ask(SetOwner {
                entity,
                owner: Owner::Subject(subject),
            })
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        // #84: with a registry attached, every joining player gets a private
        // battle instance (expand-contract contract phase). The spawned world
        // is the same scenario layout as the legacy boot world.
        let battle_id = if let Some(registry) = &self.registry {
            // #79 slice 3: the private battle's player entity spawns with the
            // sheet's kit tier (L1-2 first card, L3-4 two, L5+ full kit).
            // Exploration: seed the battle from the player's current zone
            // encounter when one is bound; hubs/None fall back to the boot
            // scenario (env HAKUREI_SCENARIO).
            let (scenario_name, mut world) = match &self.positions {
                Some(positions) => {
                    let zone_id = positions.lock().unwrap().get(&subject_ref).cloned();
                    let encounter = zone_id
                        .as_deref()
                        .and_then(hakurei_content::find_zone)
                        .and_then(|z| z.encounter);
                    match encounter {
                        Some(name) => crate::world_impl::seed_world_for(name),
                        None => crate::world_impl::seed_world_named(),
                    }
                }
                None => crate::world_impl::seed_world_named(),
            };
            // #184 slice 2: load the level too so milestone budget bonuses
            // apply on top of the tier kit.
            let sheet = match &self.sheets {
                Some(store) => Some(store.load(subject_ref.as_str()).await),
                None => None,
            };
            let (tier, level, sheet_build) = match &sheet {
                Some(s) => (s.kit_tier(), s.level, s.spell_points.clone()),
                None => (3, 1, Default::default()),
            };
            // #364: enemy-side tier scaling parity. The gate's enemy bulk /
            // boss factor / SDM coupling / ambush tables used to be
            // test-local, so live battles spawned authored-strength enemies
            // at every level (the 100 -> 87.5 -> 81.2 curve was fiction for
            // real players). Apply the SAME shared function the gate
            // delegates to, keyed on the level's difficulty rung.
            let enemy_tier = hakurei_core::progression::enemy_tier_for_level(level);
            hakurei_content::tier_scaling::apply_enemy_tier_scaling(
                &mut world,
                enemy_tier,
                &scenario_name,
            );
            if let Some(pos) = world.entities.get(&entity).map(|e| e.pos) {
                let class = world.entities.get(&entity).map(|e| e.class);
                if let Some(class) = class {
                    let faction = hakurei_core::world::FACTION_HAKUREI;
                    world.entities.remove(&entity);
                    // #401: the mastery cap is a DECLARED choice, not silent
                    // truncation — the join handshake carries the player's
                    // deck; empty keeps the legacy table-order fill so old
                    // clients and the A2A agent join unchanged. A bad
                    // declaration is a 400, not a silently different kit.
                    let mut kit = hakurei_core::progression::resolve_declared_kit(
                        class,
                        tier,
                        &req.declared_cards,
                    )
                    .map_err(|e| {
                        let full: Vec<&str> =
                            hakurei_core::world::character::spellcards_for_class(class)
                                .iter()
                                .map(|c| c.name)
                                .collect();
                        Status::invalid_argument(format!(
                            "declared_cards: {e}; full class kit: {full:?}"
                        ))
                    })?;
                    // #184 slice 2: milestone budget bonus (L7 +1 AP, L9 +2 AP +1 MP).
                    let (ap_b, mp_b) = hakurei_core::progression::milestone_budget_bonus(level);
                    kit.budgets = (kit.budgets.0 + ap_b, kit.budgets.1 + mp_b);
                    // #317: the authored build rides the handshake — keys
                    // index the RESOLVED declared kit, values are capped at
                    // 5. Empty keeps the stored sheet build so old clients
                    // and the A2A agent join unchanged. A bad key or value
                    // is a 400, not a silently different kit.
                    let build = if req.spell_points.is_empty() {
                        sheet_build
                    } else {
                        for (idx, pts) in &req.spell_points {
                            if (*idx as usize) >= kit.spellcards.len() || *pts > 5 {
                                return Err(Status::invalid_argument(format!(
                                    "spell_points: key {idx} value {pts} is outside the resolved deck ({} cards, point cap 5)",
                                    kit.spellcards.len()
                                )));
                            }
                        }
                        // Author it into the sheet so the build survives
                        // reconnects and future legacy joins.
                        if let (Some(store), Some(mut sheet)) = (&self.sheets, sheet) {
                            sheet.spell_points = req.spell_points.clone();
                            store.save(subject_ref.as_str(), &sheet).await;
                        }
                        req.spell_points.clone()
                    };
                    // #183 slice 1: the player's spell-point build overlays
                    // the kit — two same-class characters with different
                    // builds now resolve differently.
                    let kit = hakurei_core::progression::apply_spell_points(kit, &build);
                    world.spawn_entity_with_kit(entity, class, faction, pos, kit);
                }
            }
            Some(registry.spawn_battle(world, subject_ref).id)
        } else {
            None
        };
        Ok(Response::new(SelectCharacterResponse { entity, battle_id }))
    }

    async fn get_progress(
        &self,
        request: Request<GetProgressRequest>,
    ) -> Result<Response<GetProgressResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        // Durable sheet first (survives restarts); fall back to the live
        // session store for awards not yet mirrored, then defaults (#79).
        let durable = match &self.sheets {
            Some(store) => Some(store.load(&subject).await),
            None => None,
        };
        let live = self.progression.as_ref().and_then(|store| {
            store
                .try_lock()
                .ok()
                .and_then(|s| s.get(subject.as_str()).cloned())
        });
        let (xp, level) = match (live, durable) {
            // Live wins when fresher (same battle, pre-mirror).
            (Some(l), _) if l.xp > 0 => (l.xp, l.level),
            (_, Some(d)) if d.xp > 0 => (d.xp, d.level),
            _ => (0, 1),
        };
        Ok(Response::new(GetProgressResponse { xp, level }))
    }
}

/// Build the lobby service, sharing the authoritative actor with the world
/// service.
pub fn build(actor: ActorRef<WorldActor>) -> LobbyServiceImpl {
    LobbyServiceImpl {
        actor,
        registry: None,
        progression: None,
        sheets: None,
        positions: None,
    }
}
