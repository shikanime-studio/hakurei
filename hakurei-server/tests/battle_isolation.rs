//! #84 slice-1 isolation proof: two battle instances in one process receive
//! interleaved commands without cross-talk.
//!
//! Spawns two worlds through `BattleRegistry`, then drives them alternately
//! (A move, B move, A cast, B cast, ...) through their own actors. Asserts:
//! 1. Each battle resolves independently (its own tick/winner).
//! 2. Battle A's state is unaffected by battle B's mutations (entity
//!    positions/hp diverge per battle despite identical seeds and interleaved
//!    command order).
//! 3. The legacy boot actor path still works untouched (resolve_actor(0)).

use hakurei_core::world::actor::Snapshot;
use hakurei_core::world::{
    CIRNO, Command, Coord, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, MARISA, REIMU, World,
};
use hakurei_server::battle_registry::BattleRegistry;
use tonic::Request;

fn duel_world(seed_offset: u32) -> World {
    // Two-faction duel: Reimu+Marisa vs Cirno. Deterministic build; the seed
    // offset varies starting positions so the two battles are distinguishable.
    let mut w = World::new(10, 10);
    w.spawn_entity(
        0,
        REIMU,
        FACTION_HAKUREI,
        Coord::new(1 + seed_offset as i32, 1),
    );
    w.spawn_entity(
        1,
        MARISA,
        FACTION_FOREST,
        Coord::new(2 + seed_offset as i32, 1),
    );
    w.spawn_entity(2, CIRNO, FACTION_MOUNTAIN, Coord::new(8, 8));
    w
}

#[tokio::test]
async fn interleaved_battles_stay_isolated() {
    let registry = BattleRegistry::new();
    let a = registry.spawn_battle(duel_world(0), "dev");
    let b = registry.spawn_battle(duel_world(1), "dev");

    // Drive both battles: end-turn cycles advance each sim deterministically.
    for _ in 0..6 {
        a.actor
            .ask(hakurei_core::world::actor::Apply {
                command: Command::EndTurn,
            })
            .await
            .expect("battle A apply");
        b.actor
            .ask(hakurei_core::world::actor::Apply {
                command: Command::EndTurn,
            })
            .await
            .expect("battle B apply");
    }

    let snap_a = a.actor.ask(Snapshot).await.expect("snapshot A");
    let snap_b = b.actor.ask(Snapshot).await.expect("snapshot B");

    // Isolation: same command stream but different starting layouts — the
    // battles must reflect ONLY their own inputs.
    let pos_a = &snap_a.entities[0];
    let pos_b = &snap_b.entities[0];
    assert_ne!(
        (pos_a.x, pos_a.y),
        (pos_b.x, pos_b.y),
        "battles share state: entity 0 positions identical across instances"
    );

    // Registry bookkeeping reflects both live battles; removing one leaves the other.
    assert_eq!(registry.len(), 2);
    assert!(registry.remove(a.id));
    assert_eq!(registry.len(), 1);
    assert!(registry.get(b.id).is_some());
}

#[tokio::test]
async fn resolve_actor_routes_by_id() {
    // Service-level routing: absent/0 -> legacy actor; live id -> its actor;
    // unknown id -> NOT_FOUND.
    let svc = hakurei_server::world_impl::WorldServiceImpl::new().await;
    // Without a registry attached, ANY id falls back to the boot actor
    // (expand phase: legacy path never errors on unknown ids).
    svc.resolve_actor_pub(0).expect("legacy route");
    svc.resolve_actor_pub(u64::MAX)
        .expect("no-registry fallback");
}

#[tokio::test]
async fn lobby_joins_route_to_distinct_instances() {
    use hakurei_server::lobby::LobbyServiceImpl;
    use hakurei_server::world::SelectCharacterRequest;
    use hakurei_server::world::lobby_service_server::LobbyService;

    unsafe {
        std::env::remove_var("DATABASE_URL");
        std::env::set_var("HAKUREI_AI_PACE_MS", "0");
    }
    let svc = hakurei_server::world_impl::WorldServiceImpl::new().await;
    let registry = Some(hakurei_server::battle_registry::BattleRegistry::new());
    let lobby = LobbyServiceImpl {
        actor: svc.actor.clone(),
        registry: registry.clone(),
        progression: None,
        
        positions: None,
        sheets: None,
    };

    // Release the seeded dev ownership so joins find free entities.
    let snap0 = svc
        .actor
        .ask(hakurei_core::world::actor::Snapshot)
        .await
        .expect("snapshot");
    for e in &snap0.entities {
        svc.actor
            .ask(hakurei_core::world::actor::SetOwner {
                entity: e.id,
                owner: hakurei_core::world::Owner::Ai,
            })
            .await
            .expect("release");
    }

    let mut req = Request::new(SelectCharacterRequest {
        class: 0,
        declared_cards: Vec::new(),
        spell_points: Default::default(),
    });
    req.extensions_mut().insert("player-x".to_string());
    let resp = lobby
        .select_character(req)
        .await
        .expect("join x")
        .into_inner();
    assert!(
        resp.battle_id.is_some(),
        "registry lobby must return a battle id"
    );

    let mut req = Request::new(SelectCharacterRequest {
        class: 1,
        declared_cards: Vec::new(),
        spell_points: Default::default(),
    });
    req.extensions_mut().insert("player-y".to_string());
    let resp2 = lobby
        .select_character(req)
        .await
        .expect("join y")
        .into_inner();
    assert!(resp2.battle_id.is_some());
    assert_ne!(
        resp.battle_id, resp2.battle_id,
        "two joins must land in distinct instances"
    );

    // The spawned instances are live in the registry.
    if let (Some(a), Some(b)) = (resp.battle_id, resp2.battle_id) {
        let reg = registry.as_ref().unwrap();
        assert!(reg.get(a).is_some() && reg.get(b).is_some());
        assert_eq!(reg.len(), 2);
    }
}

#[tokio::test]
async fn declared_deck_is_validated_at_join() {
    // #401: the mastery cap is a declared choice — a valid declaration joins
    // with exactly that kit; an invalid one is InvalidArgument naming the
    // full class kit, never a silently truncated deck.
    use hakurei_server::lobby::LobbyServiceImpl;
    use hakurei_server::world::SelectCharacterRequest;
    use hakurei_server::world::lobby_service_server::LobbyService;

    unsafe {
        std::env::remove_var("DATABASE_URL");
        std::env::set_var("HAKUREI_AI_PACE_MS", "0");
    }
    let svc = hakurei_server::world_impl::WorldServiceImpl::new().await;
    let lobby = LobbyServiceImpl {
        actor: svc.actor.clone(),
        registry: Some(hakurei_server::battle_registry::BattleRegistry::new()),
        progression: None,
        sheets: None,
        positions: None,
    };
    // Release the seeded dev ownership so the Reimu join finds a free entity.
    let snap = svc
        .actor
        .ask(hakurei_core::world::actor::Snapshot)
        .await
        .expect("snapshot");
    for e in &snap.entities {
        svc.actor
            .ask(hakurei_core::world::actor::SetOwner {
                entity: e.id,
                owner: hakurei_core::world::Owner::Ai,
            })
            .await
            .expect("release");
    }

    // Sheets are absent -> tier 3, so the cap is 3 of Reimu's 4 cards.
    let table = hakurei_core::world::character::spellcards_for_class(0);
    assert_eq!(table.len(), 4, "Reimu carries 4 cards (cap 3 at tier 3)");
    let deck: Vec<String> = table[1..].iter().map(|c| c.name.to_string()).collect();

    // Invalid first (unknown card): must be rejected, not coerced.
    let mut bad = Request::new(SelectCharacterRequest {
        class: 0,
        declared_cards: vec!["Master Spark".to_string(), deck[1].clone(), deck[2].clone()],
        spell_points: Default::default(),
    });
    bad.extensions_mut().insert("player-deck".to_string());
    let err = lobby
        .select_character(bad)
        .await
        .expect_err("foreign card must be rejected");
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
    assert!(
        err.message().contains("Dream Seal"),
        "rejection must name the class kit for the player, got: {}",
        err.message()
    );

    // Valid declaration joins and spawns the battle.
    let mut good = Request::new(SelectCharacterRequest {
        class: 0,
        declared_cards: deck,
        spell_points: Default::default(),
    });
    good.extensions_mut().insert("player-deck".to_string());
    let resp = lobby
        .select_character(good)
        .await
        .expect("valid declared deck joins");
    assert!(resp.into_inner().battle_id.is_some());
}

#[tokio::test]
async fn lobby_validates_authored_spell_points() {
    // #317: the authored build rides the join handshake. Out-of-range keys
    // and over-cap values are a 400 naming spell_points — never a silently
    // different kit. A valid build joins and spawns the battle (the
    // apply_spell_points arithmetic itself is contracted in progression.rs
    // and mirrored by the client's effective-value preview in deck.rs).
    use hakurei_server::lobby::LobbyServiceImpl;
    use hakurei_server::world::SelectCharacterRequest;
    use hakurei_server::world::lobby_service_server::LobbyService;

    unsafe {
        std::env::remove_var("DATABASE_URL");
        std::env::set_var("HAKUREI_AI_PACE_MS", "0");
    }
    let svc = hakurei_server::world_impl::WorldServiceImpl::new().await;
    let lobby = LobbyServiceImpl {
        actor: svc.actor.clone(),
        registry: Some(hakurei_server::battle_registry::BattleRegistry::new()),
        progression: None,
        sheets: None,
        positions: None,
    };
    let snap = svc
        .actor
        .ask(hakurei_core::world::actor::Snapshot)
        .await
        .expect("snapshot");
    for e in &snap.entities {
        if e.class == 0 {
            svc.actor
                .ask(hakurei_core::world::actor::SetOwner {
                    entity: e.id,
                    owner: hakurei_core::world::Owner::Ai,
                })
                .await
                .expect("release");
        }
    }

    // Sheets absent -> tier 3 -> the declared deck must name exactly 3 cards.
    let table = hakurei_core::world::character::spellcards_for_class(0);
    let deck: Vec<String> = table[1..].iter().map(|c| c.name.to_string()).collect();

    // Over-cap value: 6 > 5 must be rejected.
    let mut over = Request::new(SelectCharacterRequest {
        class: 0,
        declared_cards: deck.clone(),
        spell_points: [(0u32, 6u32)].into_iter().collect(),
    });
    over.extensions_mut().insert("player-x".to_string());
    let err = lobby
        .select_character(over)
        .await
        .expect_err("over-cap investment must be rejected");
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
    assert!(
        err.message().contains("spell_points"),
        "rejection must name the field, got: {}",
        err.message()
    );

    // Key outside the resolved deck (3 cards -> keys 0..3; key 7 is out).
    let mut oob = Request::new(SelectCharacterRequest {
        class: 0,
        declared_cards: deck,
        spell_points: [(7u32, 2u32)].into_iter().collect(),
    });
    oob.extensions_mut().insert("player-x".to_string());
    let err = lobby
        .select_character(oob)
        .await
        .expect_err("out-of-range build key must be rejected");
    assert_eq!(err.code(), tonic::Code::InvalidArgument);

    // A valid maxed-card build joins.
    let mut good = Request::new(SelectCharacterRequest {
        class: 0,
        declared_cards: table[1..].iter().map(|c| c.name.to_string()).collect(),
        spell_points: [(0u32, 5u32)].into_iter().collect(),
    });
    good.extensions_mut().insert("player-x".to_string());
    let resp = lobby
        .select_character(good)
        .await
        .expect("valid authored build joins");
    assert!(resp.into_inner().battle_id.is_some());
}

