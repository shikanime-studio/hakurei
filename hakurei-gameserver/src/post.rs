//! Carries events to players, whichever server they are connected to (ADR-0014).
//!
//! An event goes through a Postgres notification to every server, and each one
//! passes it to the players who listen there. Nothing is stored: who is not
//! listening misses the event, so state that matters needs a table of its own
//! that clients read when they start to listen.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use crate::pg::Pool;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures::Stream;
use prost::Message;
use serde::{Deserialize, Serialize};
use sqlx::Executor as _;
use sqlx::postgres::{PgConnectOptions, PgListener};
use tokio::sync::{mpsc, watch};

use crate::duty::Duty;
use crate::pg::{pool_options, within};

/// Events that wait for a slow client. One that falls further behind is cut
/// off, and has to listen again.
const WAITING: usize = 64;
/// A player's clients on one server. The newest ones win.
const CLIENTS_PER_PLAYER: usize = 4;
const RETRY: Duration = Duration::from_secs(1);
/// After this long without an event, ask the database whether it is still there.
const QUIET_FOR: Duration = Duration::from_secs(3);
const ANSWER_FOR: Duration = Duration::from_secs(2);
/// Longest time to connect and to start hearing the other servers.
const CONNECT_FOR: Duration = Duration::from_secs(5);

struct Listeners<E> {
    next_id: u64,
    by_player: HashMap<i64, Vec<(u64, mpsc::Sender<E>)>>,
}

impl<E> Default for Listeners<E> {
    fn default() -> Self {
        Self {
            next_id: 0,
            by_player: HashMap::new(),
        }
    }
}

/// What can be sent: any Protobuf message.
pub trait Event: Message + Default + Clone + 'static {}

impl<E: Message + Default + Clone + 'static> Event for E {}

impl<E: Event> Listeners<E> {
    fn deliver(&mut self, to: &[i64], event: &E) {
        for player in to {
            if let Some(clients) = self.by_player.get_mut(player) {
                clients.retain(|(_, client)| client.try_send(event.clone()).is_ok());
            }
        }
    }
}

type Shared<E> = Arc<Mutex<Listeners<E>>>;

/// The post office. Clones share it.
pub struct Post<E> {
    listeners: Shared<E>,
    line: Option<Arc<Line>>,
}

impl<E> Clone for Post<E> {
    fn clone(&self) -> Self {
        Self {
            listeners: self.listeners.clone(),
            line: self.line.clone(),
        }
    }
}

/// The connection to the other servers.
struct Line {
    pool: Pool,
    topic: &'static str,
    /// The notification channel, once this server hears it.
    channel: watch::Receiver<Option<String>>,
    _receiving: Duty,
}

/// What travels between servers. A notification holds less than 8000 bytes.
#[derive(Serialize, Deserialize)]
struct Letter {
    to: Vec<i64>,
    /// The encoded event. A server that does not know its kind yet
    /// still passes it on.
    event: String,
}

impl<E: Event> Post<E> {
    /// Events of different types need different topics. Must run inside a Tokio
    /// runtime. Without a pool, only players of this server hear each other.
    pub fn new(pool: Option<Pool>, topic: &'static str) -> Self {
        let listeners = Shared::<E>::default();
        let line = pool.map(|pool| {
            let (heard, channel) = watch::channel(None);
            let database = pool.connect_options();
            let (heard, listeners) = (Arc::new(heard), listeners.clone());
            let receiving = Duty::new("hear the other servers", move || {
                receive(database.clone(), topic, listeners.clone(), heard.clone())
            });
            Arc::new(Line {
                pool,
                topic,
                channel,
                _receiving: receiving,
            })
        });
        Self { listeners, line }
    }

    /// Show `event` to these players, if they are listening anywhere.
    pub async fn send(&self, to: Vec<i64>, event: &E) -> Result<(), sqlx::Error> {
        let Some(line) = &self.line else {
            self.listeners.lock().unwrap().deliver(&to, event);
            return Ok(());
        };
        let event = BASE64.encode(event.encode_to_vec());
        let letter = serde_json::to_string(&Letter { to, event }).expect("plain data");
        sqlx::query("SELECT pg_notify($1 || '_' || current_schema(), $2)")
            .bind(line.topic)
            .bind(letter)
            .execute(&line.pool)
            .await?;
        Ok(())
    }

    /// Everything sent to `player` from now on. Resolves once this server
    /// hears the others.
    pub async fn listen(&self, player: i64) -> Listening<E> {
        if let Some(line) = &self.line {
            let _ = line.channel.clone().wait_for(Option::is_some).await;
        }
        let (client, events) = mpsc::channel(WAITING);
        let mut listeners = self.listeners.lock().unwrap();
        listeners.next_id += 1;
        let id = listeners.next_id;
        let clients = listeners.by_player.entry(player).or_default();
        if clients.len() == CLIENTS_PER_PLAYER {
            clients.remove(0);
        }
        clients.push((id, client));
        Listening {
            listeners: self.listeners.clone(),
            player,
            id,
            events,
        }
    }
}

/// Deliver what any server sends, until the task is stopped.
async fn receive<E: Event>(
    database: Arc<PgConnectOptions>,
    topic: &'static str,
    listeners: Shared<E>,
    heard: Arc<watch::Sender<Option<String>>>,
) {
    loop {
        // Nobody knows what was missed. Clients who listen again read everything
        // that matters.
        heard.send_replace(None);
        listeners.lock().unwrap().by_player.clear();
        let e = match receive_until_failure(&database, topic, &listeners, &heard).await {
            Ok(never) => match never {},
            Err(e) => e,
        };
        tracing::warn!(error = %e, "cannot hear the other servers");
        tokio::time::sleep(RETRY).await;
    }
}

async fn receive_until_failure<E: Event>(
    database: &PgConnectOptions,
    topic: &str,
    listeners: &Shared<E>,
    heard: &watch::Sender<Option<String>>,
) -> Result<std::convert::Infallible, sqlx::Error> {
    // Listening holds a connection for good, so it has its own. Each attempt has a
    // new pool, because the last one still waits for a connection that is dead.
    let pool = pool_options()
        .max_connections(1)
        .connect_lazy_with(database.clone());
    // Notifications reach the whole database, so servers with tables in
    // different schemas need different channels.
    let connect = async {
        let channel: String = sqlx::query_scalar("SELECT $1 || '_' || current_schema()")
            .bind(topic)
            .fetch_one(&pool)
            .await?;
        let mut line = PgListener::connect_with(&pool).await?;
        line.listen(&channel).await?;
        Ok::<_, sqlx::Error>((channel, line))
    };
    let (channel, mut line) = within(CONNECT_FOR, connect).await?;
    heard.send_replace(Some(channel));
    loop {
        let notification = match tokio::time::timeout(QUIET_FOR, line.try_recv()).await {
            Ok(Ok(Some(notification))) => notification,
            Ok(Ok(None)) => return Err(sqlx::Error::Io(ErrorKind::ConnectionReset.into())),
            Ok(Err(e)) => return Err(e),
            // A connection that only listens never notices that the other end is
            // gone.
            Err(_) => {
                within(ANSWER_FOR, line.execute("SELECT 1")).await?;
                continue;
            }
        };
        let letter = serde_json::from_str::<Letter>(notification.payload()).ok();
        let opened = letter.and_then(|Letter { to, event }| {
            let event = BASE64.decode(event).ok()?;
            Some((to, E::decode(&*event).ok()?))
        });
        match opened {
            Some((to, event)) => listeners.lock().unwrap().deliver(&to, &event),
            None => tracing::warn!("unreadable event from another server"),
        }
    }
}

/// The events of one client. Dropping it ends the listening.
pub struct Listening<E> {
    listeners: Shared<E>,
    player: i64,
    id: u64,
    events: mpsc::Receiver<E>,
}

impl<E> Stream for Listening<E> {
    type Item = E;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<E>> {
        self.events.poll_recv(cx)
    }
}

impl<E> Drop for Listening<E> {
    fn drop(&mut self) {
        let mut listeners = self.listeners.lock().unwrap();
        if let Some(clients) = listeners.by_player.get_mut(&self.player) {
            clients.retain(|(id, _)| *id != self.id);
            if clients.is_empty() {
                listeners.by_player.remove(&self.player);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt as _;

    #[tokio::test]
    async fn clients_come_and_go() {
        let post = Post::new(None, "test");
        let event = String::from("hello");
        let mut first = post.listen(1).await;
        let mut others = Vec::new();
        for _ in 0..CLIENTS_PER_PLAYER {
            others.push(post.listen(1).await);
        }
        assert_eq!(first.next().await, None, "the oldest client is cut off");

        for _ in 0..=WAITING {
            post.send(vec![1, 2], &event).await.unwrap();
        }
        let slow = others.remove(0);
        assert_eq!(slow.count().await, WAITING, "a slow client is cut off");

        drop(others);
        assert!(post.listeners.lock().unwrap().by_player.is_empty());
    }
}
