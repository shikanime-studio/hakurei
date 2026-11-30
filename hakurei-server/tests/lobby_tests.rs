//! In-process test for #104: second-client join flow (lobby + char select).
//!
//! Boots a real `WorldServiceImpl` (in-memory, no Postgres) and a
//! `LobbyServiceImpl` sharing the authoritative actor. Drives `SelectCharacter`
//! / `ListCharacters` RPCs with hand-inserted subject extensions (bypassing the
//! OIDC interceptor) so two distinct players are observable without a full IdP.
//!
//! Acceptance (issue #104):
//! - Player A claims a character; the live roster marks it taken for others.
//! - Player B cannot double-claim A's character (AlreadyExists).
//! - Player B claims the remaining character; both bindings persist.

use hakurei_core::world::actor::{OwnerOf, SetOwner, Snapshot};
use hakurei_core::world::ownership::Owner;
use hakurei_core::world::{MARISA, REIMU};
use hakurei_server::lobby::LobbyServiceImpl;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::{ListCharactersRequest, SelectCharacterRequest};
use hakurei_server::world_impl::WorldServiceImpl;
use tonic::{Request, Status};

fn lobby_req<T>(inner: T, subject: &str) -> Request<T> {
    let mut req = Request::new(inner);
    req.extensions_mut().insert(subject.to_string());
    req
}

#[tokio::test]
async fn second_client_join_flow_rejects_double_claim() {
    // In-memory, no Postgres; instant AI pacing.
    unsafe {
        std::env::remove_var("DATABASE_URL");
        std::env::set_var("HAKUREI_AI_PACE_MS", "0");
    }

    let svc = WorldServiceImpl::new().await;
    let lobby = LobbyServiceImpl {
        actor: svc.actor.clone(),
        registry: None,
        progression: None,
        
        positions: None,
        sheets: None,
    };

    // Release the seeded "dev" ownership on both player entities so the join
    // flow starts from a clean roster (the production seed binds player
    // entities to the dev subject; here we simulate an empty lobby).
    let snap0 = svc
        .actor
        .ask(hakurei_core::world::actor::Snapshot)
        .await
        .expect("snapshot");
    for e in &snap0.entities {
        if e.class == REIMU || e.class == MARISA {
            svc.actor
                .ask(SetOwner {
                    entity: e.id,
                    owner: Owner::Ai,
                })
                .await
                .expect("release");
        }
    }

    // 1. Player A claims Reimu.
    let a_claim: Result<_, Status> = lobby
        .select_character(lobby_req(
            SelectCharacterRequest {
                class: REIMU,
                declared_cards: Vec::new(),
                spell_points: Default::default(),
            },
            "player-a",
        ))
        .await;
    assert!(
        a_claim.is_ok(),
        "player-a should claim Reimu, got {a_claim:?}"
    );

    // 2. Player B lists characters: Reimu taken, Marisa free.
    let listed: Result<_, Status> = lobby
        .list_characters(lobby_req(ListCharactersRequest {}, "player-b"))
        .await;
    let chars = listed.expect("list_characters").into_inner();
    let reimu = chars
        .characters
        .iter()
        .find(|c| c.class == REIMU)
        .expect("reimu in roster");
    let marisa = chars
        .characters
        .iter()
        .find(|c| c.class == MARISA)
        .expect("marisa in roster");
    assert!(reimu.taken, "Reimu must be marked taken for player-b");
    assert!(!marisa.taken, "Marisa must be free for player-b");

    // 3. Player B cannot double-claim Reimu.
    let b_double: Result<_, Status> = lobby
        .select_character(lobby_req(
            SelectCharacterRequest {
                class: REIMU,
                declared_cards: Vec::new(),
                spell_points: Default::default(),
            },
            "player-b",
        ))
        .await;
    assert!(
        matches!(b_double, Err(ref s) if s.code() == tonic::Code::AlreadyExists),
        "player-b double-claim of Reimu must be AlreadyExists, got {b_double:?}"
    );

    // 4. Player B claims Marisa (from the remainder).
    let b_claim: Result<_, Status> = lobby
        .select_character(lobby_req(
            SelectCharacterRequest {
                class: MARISA,
                declared_cards: Vec::new(),
                spell_points: Default::default(),
            },
            "player-b",
        ))
        .await;
    assert!(
        b_claim.is_ok(),
        "player-b should claim Marisa, got {b_claim:?}"
    );

    // 5. Both bindings persist: A owns Reimu's entity, B owns Marisa's entity.
    // Resolve actual owners from the actor's ownership registry.
    let snap = svc
        .actor
        .ask(hakurei_core::world::actor::Snapshot)
        .await
        .expect("snapshot");
    let reimu_id = snap.entities.iter().find(|e| e.class == REIMU).unwrap().id;
    let marisa_id = snap.entities.iter().find(|e| e.class == MARISA).unwrap().id;

    let reimu_owner = svc
        .actor
        .ask(OwnerOf { entity: reimu_id })
        .await
        .expect("ownerof");
    let marisa_owner = svc
        .actor
        .ask(OwnerOf { entity: marisa_id })
        .await
        .expect("ownerof");

    assert_eq!(reimu_owner, Owner::Subject("player-a".to_string()));
    assert_eq!(marisa_owner, Owner::Subject("player-b".to_string()));
}

/// #364: the private-battle join path must apply the shared enemy-tier
/// scaling — a level-7 player meets the gate's top-rung field (mob bulk
/// 180, authored-boss factor 140), not the authored intro field. This is
/// the parity contract between `hakurei_content::tier_scaling` and the
/// live spawn path; the gate delegates to the identical function.
#[tokio::test]
async fn join_applies_enemy_tier_scaling_by_level() {
    unsafe {
        std::env::remove_var("DATABASE_URL");
        std::env::set_var("HAKUREI_AI_PACE_MS", "0");
    }
    let svc = WorldServiceImpl::new().await;
    // Release the seeded "dev" ownership on the player entity so the join
    // flow starts from a clean roster (same setup as the #104 flow above).
    let snap0 = svc
        .actor
        .ask(hakurei_core::world::actor::Snapshot)
        .await
        .expect("snapshot");
    for e in &snap0.entities {
        if e.class == REIMU {
            svc.actor
                .ask(SetOwner {
                    entity: e.id,
                    owner: Owner::Ai,
                })
                .await
                .expect("release");
        }
    }
    // Seed a level-7 sheet so the join resolves to the top difficulty rung.
    let store = svc.sheets.clone();
    let mut sheet = hakurei_server::sheet::CharacterSheet::default();
    sheet.level = 7;
    store.save("player-l7", &sheet).await;
    let registry = hakurei_server::battle_registry::BattleRegistry::new();
    let lobby = LobbyServiceImpl {
        actor: svc.actor.clone(),
        registry: Some(registry.clone()),
        progression: None,
        
        positions: None,
        sheets: Some(store),
    };
    let claim = lobby
        .select_character(lobby_req(
            SelectCharacterRequest {
                class: REIMU,
                declared_cards: Vec::new(),
                spell_points: Default::default(),
            },
            "player-l7",
        ))
        .await
        .expect("level-7 join");
    let battle_id = claim.into_inner().battle_id.expect("private battle id");
    let battle = registry.get(battle_id).expect("private battle registered");
    let snap = battle.actor.ask(Snapshot).await.expect("battle snapshot");
    // Skirmish mobs are authored at max_hp 100; the top rung scales them to
    // the 180 bulk table entry. Any surviving authored-override entity would
    // carry the 140 boss factor instead — both prove scaling ran.
    let enemies: Vec<_> = snap
        .entities
        .iter()
        .filter(|e| {
            e.faction != hakurei_core::world::FACTION_HAKUREI
                && e.faction != hakurei_core::world::FACTION_FOREST
        })
        .collect();
    assert!(!enemies.is_empty(), "skirmish must field enemy entities");
    for e in enemies {
        assert!(
            e.max_hp == 180 || e.max_hp == 140,
            "enemy max_hp {} is unscaled (authored 100 or 220 expected without #364 scaling)",
            e.max_hp
        );
    }
}

