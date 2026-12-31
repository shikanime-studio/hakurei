//! Many players at once on real servers, for tests that disturb those servers.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use hakurei_agent::policy::DecidePolicy as _;
use hakurei_agent::view::WorldView;
use hakurei_agent::{BattleClient, ScriptedPolicy};
use hakurei_gameserver::pg::Pool;
use tokio::task::JoinSet;

use super::process::Process;
use super::{REIMU, player};

/// Tables of its own for one test, because all servers that share a database
/// form one cluster. Returns the URL that leads to them.
pub async fn database() -> (Pool, String) {
    let url = std::env::var("DATABASE_URL").expect("set DATABASE_URL to run this test");
    let schema = format!("cluster_{}", rand::random::<u32>());
    let admin = Pool::connect(&url).await.expect("database");
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{separator}options=-csearch_path%3D{schema}");
    (Pool::connect(&url).await.unwrap(), url)
}

/// Start `n` battles, each with a player of its own.
pub async fn battles(server: &Process, n: usize) -> Vec<BattleClient> {
    let mut clients = Vec::new();
    for _ in 0..n {
        let mut client = BattleClient::connect(&server.addr, &player("p"))
            .await
            .unwrap();
        client.start_battle(REIMU).await.unwrap();
        clients.push(client);
    }
    clients
}

pub struct Finished {
    pub subject: String,
    /// Requests that failed and had to be repeated.
    pub errors: usize,
}

/// Play one battle to its end. Unlike `run_agent`, count every failure.
async fn play_one(mut client: BattleClient) -> Finished {
    let give_up = Instant::now() + Duration::from_secs(60);
    let mut errors = 0;
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let result: anyhow::Result<bool> = async {
            let world = client.get_state().await?;
            if world.winner.is_none() && world.active_entity <= 1 {
                let view = WorldView::from_proto(&world);
                let command = ScriptedPolicy.decide(&view, world.active_entity);
                if !client.apply(command).await? {
                    client.end_turn().await?;
                }
            }
            Ok(world.winner.is_some())
        }
        .await;
        match result {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => {
                eprintln!("battle {}: {e:#}", client.battle_id);
                errors += 1;
            }
        }
        assert!(
            Instant::now() < give_up,
            "battle {} never ended",
            client.battle_id
        );
    }
    Finished {
        subject: client.subject,
        errors,
    }
}

pub fn play(clients: &[BattleClient]) -> JoinSet<Finished> {
    clients.iter().cloned().map(play_one).collect()
}

/// Every battle was paid exactly once.
pub async fn assert_paid_once(db: &Pool, finished: &[Finished]) {
    let sheets: BTreeMap<String, i64> =
        sqlx::query_as("SELECT subject, (plays->>'skirmish')::bigint FROM character_sheet")
            .fetch_all(db)
            .await
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(sheets.len(), finished.len());
    for game in finished {
        assert_eq!(sheets[&game.subject], 1, "{}", game.subject);
    }
}
