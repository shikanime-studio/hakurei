//! Rooms whose game has bugs (ADR-0017). A room that panics starts again from
//! what was saved, and nobody in another room notices. The ignored tests need a
//! Postgres database: set `DATABASE_URL` and pass `--include-ignored`.

use std::time::Duration;

use hakurei_gameserver::cluster::Cluster;
use hakurei_gameserver::pg::Pool;
use hakurei_gameserver::{Command, Game, Room, RoomError, Rooms, Step, StoreError};
use sqlx::PgConnection;

/// A number that goes up, by itself as well.
#[derive(Clone)]
struct Counter(u32);

impl Room for Counter {
    const TABLE: &'static str = "room";
    type Setup = ();
    type State = u32;

    fn restore((): (), state: u32) -> Self {
        Self(state)
    }
    fn setup(&self) -> &() {
        &()
    }
    fn state(&self) -> &u32 {
        &self.0
    }
}

struct Counting {
    /// Count by itself after this long.
    every: Option<Duration>,
}

/// Its timer panics at this number, always.
const UNLUCKY: u32 = 13;

impl Game for Counting {
    type Room = Counter;
    type Effect = ();
    type Error = String;

    async fn settle(
        &self,
        _: u64,
        _: &Counter,
        (): &(),
        _: Option<&mut PgConnection>,
    ) -> Result<(), StoreError<String>> {
        Ok(())
    }

    fn timer(&self, _: &Counter) -> Option<Duration> {
        self.every
    }

    fn on_timer(&self, room: &mut Counter) -> Option<()> {
        assert_ne!(room.0, UNLUCKY, "a bug in the timer");
        room.0 += 1;
        None
    }
}

#[derive(Clone)]
struct Add(u32);

impl Command<Counting> for Add {
    type Reply = u32;

    fn apply(self, _: &Counting, room: &mut Counter) -> Result<Step<u32, ()>, String> {
        room.0 += self.0;
        assert_ne!(self.0, 0, "a bug in a command");
        Ok(Step::Changed(room.0, None))
    }
}

/// Tables of their own for one test.
async fn database() -> Pool {
    let url = std::env::var("DATABASE_URL").expect("set DATABASE_URL to run this test");
    let schema = format!("crashes_{}", rand::random::<u32>());
    let admin = Pool::connect(&url).await.expect("database");
    let create = format!("CREATE SCHEMA {schema}");
    sqlx::query(&create).execute(&admin).await.unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{separator}options=-csearch_path%3D{schema}");
    let pool = Pool::connect(&url).await.unwrap();
    let tables = include_str!("../schema.sql");
    sqlx::raw_sql(tables).execute(&pool).await.unwrap();
    pool
}

async fn a_command_that_panics_costs_nothing(pool: Option<Pool>) {
    let rooms = Rooms::new(Counting { every: None }, pool, Cluster::alone());
    let id = rooms.create(Counter(1), None).await.unwrap();
    let mut watched = rooms.view(id).await.unwrap().state;
    assert_eq!(rooms.ask(id, Add(1)).await, Ok(2));
    for sum in 3..6 {
        assert_eq!(rooms.ask(id, Add(0)).await, Err(RoomError::Crashed));
        assert_eq!(rooms.ask(id, Add(1)).await, Ok(sum));
    }
    // The one who watched from before still does.
    let seen = watched.wait_for(|sum| **sum == 5);
    let seen = tokio::time::timeout(Duration::from_secs(5), seen);
    seen.await.unwrap().expect("the stream goes on");
}

#[tokio::test]
async fn a_command_that_panics_costs_nothing_in_memory() {
    a_command_that_panics_costs_nothing(None).await;
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_command_that_panics_costs_nothing_saved() {
    a_command_that_panics_costs_nothing(Some(database().await)).await;
}

#[tokio::test(start_paused = true)]
async fn a_room_that_always_panics_rests_and_leaves_the_others_alone() {
    let every = Some(Duration::from_millis(100));
    let rooms = Rooms::new(Counting { every }, None, Cluster::alone());
    let broken = rooms.create(Counter(UNLUCKY - 1), None).await.unwrap();
    let fine = rooms.create(Counter(UNLUCKY + 1), None).await.unwrap();
    let watched = rooms.view(broken).await.unwrap().state;

    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(*watched.borrow().clone(), UNLUCKY);
    assert!(watched.has_changed().is_err(), "watchers are let go");
    assert_eq!(rooms.ask(broken, Add(1)).await, Err(RoomError::Broken));
    assert!(rooms.ask(fine, Add(1)).await.unwrap() > UNLUCKY + 40);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_room_whose_save_is_uncertain_reads_it_again() {
    let pool = database().await;
    let every = Some(Duration::from_millis(50));
    let rooms = Rooms::new(Counting { every }, Some(pool.clone()), Cluster::alone());
    let id = rooms.create(Counter(UNLUCKY + 1), None).await.unwrap();
    let mut watched = rooms.view(id).await.unwrap().state;

    // Saves fail for a while, but the server hears nothing else about it.
    let rename = |from: &str, to: &str| format!("ALTER TABLE {from} RENAME TO {to}");
    sqlx::query(&rename("room", "away"))
        .execute(&pool)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(rooms.ask(id, Add(1)).await.is_err());
    // What it had sent may have counted after all.
    sqlx::query("UPDATE away SET state = '100', revision = revision + 1")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(&rename("away", "room"))
        .execute(&pool)
        .await
        .unwrap();
    let goes_on = watched.wait_for(|sum| **sum > 102);
    let goes_on = tokio::time::timeout(Duration::from_secs(5), goes_on);
    goes_on.await.unwrap().expect("the same stream goes on");
}
