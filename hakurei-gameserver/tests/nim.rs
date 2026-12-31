//! A whole other game on the SDK: Nim. Two players take one to three stones in
//! turn, and who takes the last one wins. Who thinks too long takes one stone.
//!
//! It shows what a game has to write, and that rooms keep their promises
//! without any of Hakurei's rules. The ignored tests need a Postgres database:
//! set `DATABASE_URL` and pass `--include-ignored`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use hakurei_gameserver::cluster::Cluster;
use hakurei_gameserver::follow::{Updates, follow};
use hakurei_gameserver::pg::Pool;
use hakurei_gameserver::{Command, Game, Room, RoomError, Rooms, Step, StoreError};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use tokio_stream::StreamExt as _;
use tonic::Status;

/// The players, in the order of their turns.
type Players = [String; 2];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Heap {
    stones: u32,
    turn: usize,
}

#[derive(Clone)]
struct Table {
    players: Players,
    heap: Heap,
}

impl Room for Table {
    const TABLE: &'static str = "room";
    type Setup = Players;
    type State = Heap;

    fn restore(players: Players, heap: Heap) -> Self {
        Self { players, heap }
    }

    fn setup(&self) -> &Players {
        &self.players
    }

    fn state(&self) -> &Heap {
        &self.heap
    }
}

impl Table {
    fn new(stones: u32) -> Self {
        Self {
            players: ["ann".into(), "bob".into()],
            heap: Heap { stones, turn: 0 },
        }
    }

    /// Take stones. Returns the winner if they were the last.
    fn take(&mut self, stones: u32) -> Option<Won> {
        let player = &self.players[self.heap.turn];
        self.heap.stones -= stones;
        self.heap.turn = 1 - self.heap.turn;
        (self.heap.stones == 0).then(|| Won(player.clone()))
    }
}

struct Won(String);

#[derive(Debug, PartialEq)]
enum Foul {
    NotYourTurn,
    NotThatMany,
    /// The prize could not be paid.
    NoPrize,
}

impl std::fmt::Display for Foul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

struct Nim {
    patience: Option<Duration>,
    /// Winners, where there is no database.
    winners: Arc<Mutex<Vec<String>>>,
}

impl Game for Nim {
    type Room = Table;
    type Effect = Won;
    type Error = Foul;

    async fn settle(
        &self,
        _: u64,
        _: &Table,
        Won(player): &Won,
        db: Option<&mut PgConnection>,
    ) -> Result<(), StoreError<Foul>> {
        let Some(db) = db else {
            self.winners.lock().unwrap().push(player.clone());
            return Ok(());
        };
        let paid = sqlx::query("UPDATE purse SET coins = coins + 1 WHERE player = $1")
            .bind(player)
            .execute(db)
            .await?;
        match paid.rows_affected() {
            0 => Err(StoreError::Refused(Foul::NoPrize)),
            _ => Ok(()),
        }
    }

    fn timer(&self, table: &Table) -> Option<Duration> {
        self.patience.filter(|_| table.heap.stones > 0)
    }

    fn on_timer(&self, table: &mut Table) -> Option<Won> {
        table.take(1)
    }
}

#[derive(Clone)]
struct Take(&'static str, u32);

impl Command<Nim> for Take {
    /// How many stones are left.
    type Reply = u32;

    fn apply(self, _: &Nim, table: &mut Table) -> Result<Step<u32, Won>, Foul> {
        let Take(player, stones) = self;
        if table.players[table.heap.turn] != player {
            return Err(Foul::NotYourTurn);
        }
        if !(1..=3).contains(&stones) || stones > table.heap.stones {
            return Err(Foul::NotThatMany);
        }
        let won = table.take(stones);
        Ok(Step::Changed(table.heap.stones, won))
    }
}

fn nim(patience: Option<Duration>) -> Nim {
    Nim {
        patience,
        winners: Arc::default(),
    }
}

#[tokio::test]
async fn a_match_is_played_and_paid() {
    let game = nim(None);
    let winners = game.winners.clone();
    let rooms = Rooms::new(game, None, Cluster::alone());
    let id = rooms.create(Table::new(5), None).await.unwrap();

    let refused = |foul| Err(RoomError::Refused(foul));
    assert_eq!(
        rooms.ask(id, Take("bob", 1)).await,
        refused(Foul::NotYourTurn)
    );
    assert_eq!(
        rooms.ask(id, Take("ann", 4)).await,
        refused(Foul::NotThatMany)
    );
    let view = rooms.view(id).await.unwrap();
    assert_eq!(view.state.borrow().stones, 5, "a refusal changes nothing");

    assert_eq!(rooms.ask(id, Take("ann", 3)).await, Ok(2));
    assert_eq!(rooms.ask(id, Take("bob", 2)).await, Ok(0));
    assert_eq!(*winners.lock().unwrap(), ["bob"]);
}

#[tokio::test]
async fn who_thinks_too_long_takes_one_stone() {
    let game = nim(Some(Duration::from_millis(10)));
    let winners = game.winners.clone();
    let rooms = Rooms::new(game, None, Cluster::alone());
    let id = rooms.create(Table::new(3), None).await.unwrap();
    let mut heap = rooms.view(id).await.unwrap().state;
    let over = heap.wait_for(|heap| heap.stones == 0);
    let over = tokio::time::timeout(Duration::from_secs(5), over);
    over.await.expect("the timer goes on by itself").unwrap();
    assert_eq!(*winners.lock().unwrap(), ["ann"]);
}

/// Tables of their own for one test, because servers that share a database form
/// one cluster.
async fn database() -> Pool {
    let url = std::env::var("DATABASE_URL").expect("set DATABASE_URL to run this test");
    let schema = format!("nim_{}", rand::random::<u32>());
    let admin = Pool::connect(&url).await.expect("database");
    let create = format!("CREATE SCHEMA {schema}");
    sqlx::query(&create).execute(&admin).await.unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{separator}options=-csearch_path%3D{schema}");
    let pool = Pool::connect(&url).await.unwrap();
    let tables = concat!(
        include_str!("../schema.sql"),
        "CREATE TABLE purse (player TEXT PRIMARY KEY, coins INT NOT NULL);
         INSERT INTO purse VALUES ('ann', 0);"
    );
    sqlx::raw_sql(tables).execute(&pool).await.unwrap();
    pool
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_prize_and_the_end_are_saved_together_or_not_at_all() {
    let pool = database().await;
    let rooms = Rooms::new(nim(None), Some(pool.clone()), Cluster::alone());
    let id = rooms.create(Table::new(4), None).await.unwrap();
    assert_eq!(rooms.ask(id, Take("ann", 1)).await, Ok(3));
    // Bob has no purse, so he cannot win.
    let refused = rooms.ask(id, Take("bob", 3)).await;
    assert_eq!(refused, Err(RoomError::Refused(Foul::NoPrize)));
    assert_eq!(rooms.peek(id).await.unwrap().unwrap().stones, 3);
    assert_eq!(rooms.view(id).await.unwrap().state.borrow().stones, 3);

    assert_eq!(rooms.ask(id, Take("bob", 1)).await, Ok(2));
    assert_eq!(rooms.ask(id, Take("ann", 2)).await, Ok(0));
    let coins: i32 = sqlx::query_scalar("SELECT coins FROM purse WHERE player = 'ann'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(coins, 1);
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn two_servers_with_one_room_lose_no_move() {
    let pool = database().await;
    // Both are alone, so each believes that it owns every room.
    let server = || Rooms::new(nim(None), Some(pool.clone()), Cluster::alone());
    let (a, b) = (server(), server());
    let id = a.create(Table::new(9), None).await.unwrap();
    let not_your_turn = Err(RoomError::Refused(Foul::NotYourTurn));
    assert_eq!(b.ask(id, Take("ann", 1)).await, Ok(8));
    // In A's old copy it is still Ann's turn. She must not move twice.
    assert_eq!(a.ask(id, Take("ann", 1)).await, not_your_turn);
    assert_eq!(a.ask(id, Take("bob", 1)).await, Ok(7));
    // Nor may Bob, on B.
    assert_eq!(b.ask(id, Take("bob", 1)).await, not_your_turn);
    assert_eq!(b.ask(id, Take("ann", 1)).await, Ok(6));
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_watcher_follows_the_room_to_its_next_owner() {
    let pool = database().await;
    let cluster = |port: u16| {
        let url = format!("http://127.0.0.1:{port}");
        Cluster::new(&pool, &url).unwrap()
    };
    let (first, second) = (cluster(1), cluster(2));
    let rooms = |cluster: &Cluster| Rooms::new(nim(None), Some(pool.clone()), cluster.clone());
    let (a, b) = (rooms(&first), rooms(&second));
    first.join().await.unwrap();
    // The first server is on its own, so it owns every room.
    let id = a.create(Table::new(9), None).await.unwrap();

    // A real service would ask the owner over gRPC.
    let watch = {
        let (first, a, b) = (first.clone(), a.clone(), b.clone());
        move || {
            let (first, a, b) = (first.clone(), a.clone(), b.clone());
            async move {
                let owner = if first.owner(id)?.is_none() { a } else { b };
                let updates = owner.updates(id, |heap| heap.stones).await;
                updates.map_err(|e| Status::unavailable(e.to_string()))
            }
        }
    };
    // A third server holds the client's stream.
    let mut stones: Updates<u32> = follow(&Cluster::alone(), watch).await.unwrap();
    assert_eq!(stones.next().await.unwrap().unwrap(), 9);
    assert_eq!(a.ask(id, Take("ann", 1)).await, Ok(8));
    assert_eq!(stones.next().await.unwrap().unwrap(), 8);

    second.join().await.unwrap();
    first.leave().await;
    assert_eq!(b.ask(id, Take("bob", 1)).await, Ok(7));
    let moved = tokio::time::timeout(Duration::from_secs(10), async {
        while stones.next().await.unwrap().unwrap() != 7 {}
    });
    moved.await.expect("the stream goes on");
}
