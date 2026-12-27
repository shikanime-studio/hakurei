//! Starting and joining battles through the lobby (#20, #104, #364, #401, #317).

mod common;

use common::{MARISA, REIMU, req, server, start, state, travel, walk_to};
use hakurei_core::world::character::spellcards_for_class;
use hakurei_server::ServerState;
use hakurei_server::sheet::CharacterSheet;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::{
    ListCharactersRequest, SelectCharacterRequest, SelectCharacterResponse,
};
use tonic::{Code, Status};

async fn select(
    server: &ServerState,
    subject: &str,
    request: SelectCharacterRequest,
) -> Result<SelectCharacterResponse, Status> {
    server
        .lobby_service()
        .select_character(req(subject, request))
        .await
        .map(|r| r.into_inner())
}

fn join(battle_id: u64, class: u32) -> SelectCharacterRequest {
    SelectCharacterRequest {
        class,
        battle_id: Some(battle_id),
        ..Default::default()
    }
}

async fn set_level(server: &ServerState, subject: &str, level: u32) {
    let sheet = CharacterSheet {
        level,
        ..Default::default()
    };
    server.sheets.save(subject, &sheet).await.unwrap();
}

#[tokio::test]
async fn every_player_gets_their_own_battle() {
    let server = server();
    let a = start(&server, "a", REIMU).await;
    let b = start(&server, "b", REIMU).await;
    assert_ne!(a, b);
    assert!(a != 0 && b != 0, "0 means no battle");
}

#[tokio::test]
async fn friend_joins_with_the_character_nobody_picked() {
    let server = server();
    let id = start(&server, "a", REIMU).await;

    let list = ListCharactersRequest {
        battle_id: Some(id),
    };
    let taken: Vec<_> = server
        .lobby_service()
        .list_characters(req("b", list))
        .await
        .unwrap()
        .into_inner()
        .characters
        .into_iter()
        .map(|c| (c.class, c.taken))
        .collect();
    assert_eq!(taken, [(REIMU, true), (MARISA, false)]);

    let refused = select(&server, "b", join(id, REIMU)).await.unwrap_err();
    assert_eq!(refused.code(), Code::AlreadyExists);

    let joined = select(&server, "b", join(id, MARISA)).await.unwrap();
    assert_eq!((joined.battle_id, joined.entity), (id, 1));

    let refused = select(&server, "c", join(id, MARISA)).await.unwrap_err();
    assert_eq!(refused.code(), Code::AlreadyExists);
    let missing = select(&server, "b", join(id ^ 1, MARISA)).await;
    assert_eq!(missing.unwrap_err().code(), Code::NotFound);
}

/// #364: enemies meet the player's level.
#[tokio::test]
async fn enemies_scale_with_the_level() {
    let server = server();
    set_level(&server, "veteran", 7).await;
    let id = start(&server, "veteran", REIMU).await;
    let world = state(&server, id).await;
    let enemies: Vec<_> = world.entities.iter().filter(|e| e.faction > 1).collect();
    assert!(!enemies.is_empty());
    for e in enemies {
        assert_eq!(e.max_hp, 180, "a level-7 skirmish fields the top rung");
    }
}

#[tokio::test]
async fn battle_is_the_one_the_player_stands_at() {
    let mut server = server();
    server.practice_scenario = None;
    let request = SelectCharacterRequest {
        class: MARISA,
        ..Default::default()
    };
    let refused = select(&server, "a", request.clone()).await.unwrap_err();
    assert_eq!(
        refused.code(),
        Code::FailedPrecondition,
        "the shrine is safe"
    );

    walk_to(&server, "a", "mansion_hall").await;
    let id = start(&server, "a", MARISA).await;
    let world = state(&server, id).await;
    assert_eq!((world.width, world.height), (10, 12), "the mansion's map");
    assert_eq!(world.entities.len(), 4, "the boss has her guard (#342)");
    let marisa = &world.entities[1];
    assert_eq!(marisa.faction, 1, "Marisa keeps her own faction");

    travel(&server, "a", "misty_lake").await.unwrap();
    let refused = select(&server, "a", request).await.unwrap_err();
    assert_eq!(
        refused.code(),
        Code::FailedPrecondition,
        "off the encounter"
    );
}

/// #401: a declared deck is taken as declared or refused.
#[tokio::test]
async fn declared_deck_is_validated() {
    let server = server();
    set_level(&server, "a", 5).await;
    let table = spellcards_for_class(REIMU);
    let deck: Vec<String> = table[1..].iter().map(|c| c.name.to_string()).collect();
    assert_eq!(deck.len(), 3, "level 5 allows three cards");

    let mut foreign = deck.clone();
    foreign[0] = "Master Spark".into();
    let refused = select(
        &server,
        "a",
        SelectCharacterRequest {
            declared_cards: foreign,
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert_eq!(refused.code(), Code::InvalidArgument);
    assert!(
        refused.message().contains("Dream Seal"),
        "names the full kit"
    );

    let joined = select(
        &server,
        "a",
        SelectCharacterRequest {
            declared_cards: deck,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let world = state(&server, joined.battle_id).await;
    let costs: Vec<_> = world.entities[0]
        .spellcards
        .iter()
        .map(|c| c.ap_cost)
        .collect();
    let declared: Vec<_> = table[1..].iter().map(|c| c.ap_cost).collect();
    assert_eq!(costs, declared);
}

/// #317: a build is taken as authored or refused, and remembered.
#[tokio::test]
async fn spell_points_are_validated_and_remembered() {
    let server = server();
    let with_points = |card, points| SelectCharacterRequest {
        class: REIMU,
        spell_points: [(card, points)].into(),
        ..Default::default()
    };
    for (card, points) in [(0, 6), (7, 2)] {
        let refused = select(&server, "a", with_points(card, points)).await;
        let refused = refused.unwrap_err();
        assert_eq!(refused.code(), Code::InvalidArgument);
        assert!(refused.message().contains("spell_points"));
    }
    let plain = start(&server, "a", REIMU).await;
    let built = select(&server, "a", with_points(0, 3)).await.unwrap();
    let again = start(&server, "a", REIMU).await;

    let mut powers = Vec::new();
    for id in [plain, built.battle_id, again] {
        powers.push(state(&server, id).await.entities[0].spellcards[0].power);
    }
    assert!(powers[1] > powers[0], "points raise the card");
    assert_eq!(powers[2], powers[1], "the next battle uses the same build");
}
