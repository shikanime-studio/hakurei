//! A database that goes silent at the worst moments: its machine is gone, but
//! nothing closed the connections. Needs DATABASE_URL.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use hakurei_gameserver::pg::Pool;
use hakurei_gameserver::post::Post;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

/// The message with which sqlx tests a connection.
const TEST: &[u8] = b"S\0\0\0\x04";

/// What a connection says last, and how often it is answered before that.
type Trap = Arc<Mutex<Option<(&'static [u8], usize)>>>;

/// Stands before the database. Whatever springs the trap gets no answer, nor does
/// anything after it on the same connection. Other connections go on.
async fn proxy(trap: Trap) -> String {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let (_, rest) = url.split_once('@').expect("a URL with a user");
    let database = rest.split_once('/').expect("a database").0.to_string();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let here = listener.local_addr().unwrap();
    let through = url.replacen(&format!("@{database}/"), &format!("@{here}/"), 1);
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let server = TcpStream::connect(&database).await.unwrap();
            tokio::spawn(pass(client, server, trap.clone()));
        }
    });
    through
}

async fn pass(client: TcpStream, server: TcpStream, trap: Trap) {
    let (mut from_client, mut to_client) = client.into_split();
    let (mut from_server, mut to_server) = server.into_split();
    tokio::spawn(async move { tokio::io::copy(&mut from_server, &mut to_client).await });
    let mut buffer = [0; 8192];
    while let Ok(n @ 1..) = from_client.read(&mut buffer).await {
        if springs(&trap, &buffer[..n]) {
            std::future::pending::<()>().await;
        }
        to_server.write_all(&buffer[..n]).await.unwrap();
    }
}

fn springs(trap: &Trap, said: &[u8]) -> bool {
    let mut trap = trap.lock().unwrap();
    let Some((last, answers)) = trap.as_mut() else {
        return false;
    };
    // A test ends most messages, so it only counts alone.
    let meant = match *last {
        TEST => said == TEST,
        last => said.windows(last.len()).any(|part| part == last),
    };
    if !meant {
        return false;
    }
    if let Some(left) = answers.checked_sub(1) {
        *answers = left;
        return false;
    }
    *trap = None;
    true
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_silent_database_costs_no_place_in_the_pool() {
    for answers in 0..3 {
        let trap = Trap::default();
        let pool = Pool::new(proxy(trap.clone()).await.parse().unwrap(), 1);
        let conn = pool.acquire().await.unwrap();
        *trap.lock().unwrap() = Some((TEST, answers));
        drop(conn);
        // Either a test of the return gets no answer, or the one before a use.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let one = sqlx::query_scalar("SELECT 1").fetch_one(&pool).await;
        assert_eq!(one.ok(), Some(1), "silent after {answers} answers");
    }
}

/// However far a server got with it, it starts again.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_server_hears_the_others_although_the_database_went_silent() {
    for last in [&b"current_schema"[..], b"LISTEN "] {
        let trap = Trap::default();
        let pool = Pool::new(proxy(trap.clone()).await.parse().unwrap(), 1);
        *trap.lock().unwrap() = Some((last, 0));
        let post = Post::<String>::new(Some(pool), "silence");
        let heard = tokio::time::timeout(Duration::from_secs(10), post.listen(1)).await;
        assert!(trap.lock().unwrap().is_none(), "the database went silent");
        assert!(heard.is_ok(), "deaf since {}", last.escape_ascii());
    }
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn a_transaction_that_is_dropped_changes_nothing() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    // One connection, so that a transaction left open would show.
    let pool = Pool::new(url.parse().unwrap(), 1);
    let make = "CREATE TEMPORARY TABLE marks (n INT)";
    sqlx::query(make).execute(&pool).await.unwrap();
    for (n, commit) in [(1, false), (2, true)] {
        let mut tx = pool.begin().await.unwrap();
        let insert = sqlx::query("INSERT INTO marks VALUES ($1)").bind(n);
        insert.execute(&mut *tx).await.unwrap();
        if commit {
            tx.commit().await.unwrap();
        }
    }
    let marks = sqlx::query_scalar::<_, i32>("SELECT n FROM marks");
    assert_eq!(marks.fetch_all(&pool).await.unwrap(), [2]);
}
