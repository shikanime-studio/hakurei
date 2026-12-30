//! The whole story, played through the services.

mod common;

use common::{REIMU, player, req, server, start, walk_to};
use hakurei_content::story::{Objective, current_step, steps, story_fight};
use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_gameserver::store::Store;
use hakurei_server::ServerState;
use hakurei_server::battles::{BattleRules, Effect};
use hakurei_server::world::story_service_server::StoryService;
use hakurei_server::world::{FinishTalkRequest, GetStoryRequest, StoryProgress};
use std::collections::BTreeMap;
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

async fn place(server: &ServerState, subject: &str) -> Option<&'static str> {
    let standing = server.locations.load(subject).await.unwrap();
    standing.spot.place().map(|p| p.id)
}

/// Check that the duel of the current step starts here, then end it as if it had
/// been played.
async fn end(server: &ServerState, store: &Store<BattleRules>, subject: &str, outcome: Outcome) {
    let place = place(server, subject).await.unwrap();
    let before = finished(server, subject).await;
    let scenario = story_fight(before.as_deref(), place).expect("the story asks for a duel here");
    let id = start(server, subject, REIMU).await;
    let world = hakurei_content::find_scenario(scenario).build().unwrap();
    let seen = common::state(server, id).await;
    let classes: Vec<_> = seen.entities.iter().map(|e| e.class).collect();
    let expected: Vec<_> = world.entities.values().map(|e| e.class).collect();
    assert_eq!(classes, expected, "{scenario} starts");
    assert!(seen.entities.iter().all(|e| !e.spellcards.is_empty()));

    // The battle below stands in for the one that ties the player here.
    server.locations.give_up(subject).await.unwrap();
    walk_to(server, subject, place).await;
    let step = current_step(before.as_deref()).map(|s| s.id);
    record(store, subject, scenario, step, outcome).await;
}

/// Save the end of a battle, through the store that a real last blow goes
/// through.
async fn record(
    store: &Store<BattleRules>,
    subject: &str,
    scenario: &str,
    story_step: Option<&str>,
    outcome: Outcome,
) {
    let world = hakurei_content::find_scenario(scenario).build().unwrap();
    let kit = hakurei_core::world::sim::kit_for_tier(REIMU, 1);
    let (mut battle, _) =
        hakurei_server::battle::Battle::new(scenario, world, subject, REIMU, kit).unwrap();
    battle.state.story_step = story_step.map(String::from);
    let id = u64::from(rand::random::<u32>());
    store.create(id, 0, &battle, None).await.unwrap();
    let result = BattleOutcome {
        outcome,
        scenario: scenario.into(),
    };
    let results = BTreeMap::from([(subject.to_string(), result)]);
    let ended = Effect::Ended(results);
    let saved = store.save(id, 0, &battle, false, Some(&ended)).await;
    saved.unwrap();
}

/// The store that the server's battles use.
fn store(server: &ServerState, pool: Option<hakurei_gameserver::pg::Pool>) -> Store<BattleRules> {
    let rules = BattleRules {
        ai_pace: Duration::ZERO,
        sheets: server.sheets.clone(),
        story: server.story.clone(),
        locations: server.locations.clone(),
        features: server.features.clone(),
        scripts: hakurei_script_host::Scripts::default(),
    };
    Store::new(rules, pool)
}

async fn play_the_story(server: ServerState, store: Store<BattleRules>) {
    let me = player("reader");
    // Joining a battle creates the account, but `record` skips joining.
    server.accounts.get_or_create(&me).await.unwrap();
    assert_eq!(finished(&server, &me).await, None);
    let mut last = None;
    for step in steps() {
        // Being elsewhere, or skipping ahead, does not work.
        if step.objective == Objective::Talk && place(&server, &me).await != Some(step.place) {
            assert_eq!(
                talk(&server, &me, step.id).await,
                Err(Code::FailedPrecondition)
            );
        }
        if step.id != steps().last().unwrap().id {
            let ahead = talk(&server, &me, steps().last().unwrap().id).await;
            assert_eq!(ahead, Err(Code::FailedPrecondition));
        }
        walk_to(&server, &me, step.place).await;
        match step.objective {
            Objective::Talk => {
                let progress = talk(&server, &me, step.id).await.unwrap();
                assert_eq!(progress.finished_step.as_deref(), Some(step.id));
                // Asking twice is harmless.
                assert_eq!(talk(&server, &me, step.id).await, Ok(progress));
            }
            Objective::Win(scenario) => {
                // The same opponents met elsewhere, or for an older step.
                for other in [None, Some("shrine_ledger"), last.as_deref()] {
                    record(&store, &me, scenario, other, Outcome::Win).await;
                    assert_eq!(finished(&server, &me).await, last);
                }
                assert_eq!(
                    talk(&server, &me, step.id).await,
                    Err(Code::FailedPrecondition)
                );
                for other in [Outcome::Loss, Outcome::Draw] {
                    end(&server, &store, &me, other).await;
                    assert_eq!(finished(&server, &me).await, last);
                    walk_to(&server, &me, step.place).await;
                }
                end(&server, &store, &me, Outcome::Win).await;
            }
        }
        last = Some(step.id.to_string());
        assert_eq!(finished(&server, &me).await, last);
    }
    // The zones keep their own encounters afterwards.
    walk_to(&server, &me, "lake_ice").await;
    start(&server, &me, REIMU).await;
    assert_eq!(finished(&server, &player("other")).await, None);
}

#[tokio::test]
async fn the_story_plays_from_start_to_end() {
    let server = server();
    let store = store(&server, None);
    play_the_story(server, store).await;
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn the_story_is_saved() {
    let pool = hakurei_server::db::connect().await.unwrap();
    assert!(pool.is_some(), "set DATABASE_URL to run this test");
    let cluster = hakurei_server::cluster::Cluster::alone();
    let server = ServerState::new(pool.clone(), Duration::ZERO, cluster);
    let store = store(&server, pool);
    play_the_story(server, store).await;
}

/// What `SelectCharacter` started decides, not the name of the scenario.
#[tokio::test]
async fn only_the_duel_at_the_place_of_the_step_belongs_to_the_story() {
    let server = server();
    let me = player("wanderer");
    let step_of = async |place: &str| {
        walk_to(&server, &me, place).await;
        let id = start(&server, &me, REIMU).await;
        let view = server.battles.view(id).await.unwrap();
        view.state.borrow().story_step.clone()
    };
    assert_eq!(step_of("forest_clearing").await, None);
    walk_to(&server, &me, "shrine_reimu").await;
    talk(&server, &me, "shrine_ledger").await.unwrap();
    assert_eq!(step_of("forest_clearing").await, None);
    let step = step_of("forest_marisa").await;
    assert_eq!(step.as_deref(), Some("forest_double"));
}
