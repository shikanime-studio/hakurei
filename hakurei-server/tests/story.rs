//! The whole story, played through the services.

mod common;

use common::{REIMU, player, req, server, start};
use hakurei_content::story::{Objective, STEPS, story_fight};
use hakurei_content::{Zone, find_zone};
use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_server::ServerState;
use hakurei_server::battle_store::BattleStore;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::story_service_server::StoryService;
use hakurei_server::world::{FinishTalkRequest, GetStoryRequest, StoryProgress, TravelRequest};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;
use tonic::Code;

async fn finished(server: &ServerState, subject: &str) -> Option<String> {
    let progress = server
        .story_service()
        .get_story(req(subject, GetStoryRequest {}))
        .await;
    progress.unwrap().into_inner().finished_step
}

async fn talk(server: &ServerState, subject: &str, step: &str) -> Result<StoryProgress, Code> {
    let request = FinishTalkRequest { step: step.into() };
    let answer = server
        .story_service()
        .finish_talk(req(subject, request))
        .await;
    answer.map(|r| r.into_inner()).map_err(|e| e.code())
}

fn route(from: &'static Zone, to: &str) -> Vec<&'static str> {
    let mut open = VecDeque::from([(from, vec![])]);
    while let Some((zone, path)) = open.pop_front() {
        if zone.id == to {
            return path;
        }
        // The graph is small and connected, so long detours never matter.
        for next in zone.links {
            let path = path.iter().copied().chain([*next]).collect();
            open.push_back((find_zone(next).unwrap(), path));
        }
    }
    unreachable!("the zones are connected")
}

async fn travel(server: &ServerState, subject: &str, to: &str) {
    let here = server.overworld.zone_of(subject).await.unwrap();
    for zone in route(find_zone(&here).unwrap(), to) {
        let request = TravelRequest {
            target_zone: zone.into(),
        };
        server
            .overworld
            .travel(req(subject, request))
            .await
            .unwrap();
    }
}

/// End the battle as if the player had won or lost it, through the store that
/// a real last blow goes through.
async fn end(server: &ServerState, store: &BattleStore, subject: &str, outcome: Outcome) {
    let zone = server.overworld.zone_of(subject).await.unwrap();
    let before = finished(server, subject).await;
    let scenario = story_fight(before.as_deref(), &zone).expect("the story asks for a duel here");
    let id = start(server, subject, REIMU).await;
    let world = hakurei_content::find_scenario(scenario).build().unwrap();
    let seen = common::state(server, id).await;
    let classes: Vec<_> = seen.entities.iter().map(|e| e.class).collect();
    let expected: Vec<_> = world.entities.values().map(|e| e.class).collect();
    assert_eq!(classes, expected, "{scenario} starts");
    assert!(seen.entities.iter().all(|e| !e.spellcards.is_empty()));

    let kit = hakurei_core::world::sim::kit_for_tier(REIMU, 1);
    let (battle, _) =
        hakurei_server::battle::Battle::new(scenario, world, subject, REIMU, kit).unwrap();
    let id = u64::from(rand::random::<u32>());
    store.create(id, 0, &battle).await.unwrap();
    let result = BattleOutcome {
        outcome,
        scenario: scenario.into(),
    };
    let results = BTreeMap::from([(subject.to_string(), result)]);
    store.save(id, 0, &battle, false, results).await.unwrap();
}

async fn play_the_story(server: ServerState, store: BattleStore) {
    let me = player("reader");
    assert_eq!(finished(&server, &me).await, None);
    let mut last = None;
    for step in STEPS {
        // Being elsewhere, or skipping ahead, does not work.
        let here = server.overworld.zone_of(&me).await.unwrap();
        if step.objective == Objective::Talk && here != step.zone {
            assert_eq!(
                talk(&server, &me, step.id).await,
                Err(Code::FailedPrecondition)
            );
        }
        if step.id != STEPS[STEPS.len() - 1].id {
            let ahead = talk(&server, &me, "shrine_epilogue").await;
            assert_eq!(ahead, Err(Code::FailedPrecondition));
        }
        travel(&server, &me, step.zone).await;
        match step.objective {
            Objective::Talk => {
                let progress = talk(&server, &me, step.id).await.unwrap();
                assert_eq!(progress.finished_step.as_deref(), Some(step.id));
                // Asking twice is harmless.
                assert_eq!(talk(&server, &me, step.id).await, Ok(progress));
            }
            Objective::Win(_) => {
                assert_eq!(
                    talk(&server, &me, step.id).await,
                    Err(Code::FailedPrecondition)
                );
                end(&server, &store, &me, Outcome::Loss).await;
                assert_eq!(finished(&server, &me).await, last);
                end(&server, &store, &me, Outcome::Win).await;
            }
        }
        last = Some(step.id.to_string());
        assert_eq!(finished(&server, &me).await, last);
    }
    // The zones keep their own encounters afterwards.
    start(&server, &me, REIMU).await;
    assert_eq!(finished(&server, &player("other")).await, None);
}

#[tokio::test]
async fn the_story_plays_from_start_to_end() {
    let server = server();
    let store = BattleStore::new(None, server.sheets.clone(), server.story.clone());
    play_the_story(server, store).await;
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn the_story_is_saved() {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "set DATABASE_URL to run this test");
    let cluster = hakurei_server::cluster::Cluster::alone();
    let server = ServerState::new(pool.clone(), Duration::ZERO, cluster);
    let store = BattleStore::new(pool, server.sheets.clone(), server.story.clone());
    play_the_story(server, store).await;
}
