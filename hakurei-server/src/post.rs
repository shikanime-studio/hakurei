//! Carries events to players, whichever server they are connected to (ADR-0014).
//!
//! An event goes through a Postgres notification to every server, and each one
//! passes it to the players who listen there. Nothing is stored: who is not
//! listening misses the event, so state that matters needs a table of its own
//! that clients read when they start to listen.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures::Stream;
use prost::Message as _;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::postgres::{PgListener, PgPoolOptions};
use tokio::sync::{mpsc, watch};
use tokio::task::AbortHandle;

use crate::world::SocialEvent;

/// Events that wait for a slow client. One that falls further behind is cut
/// off, and has to listen again.
const WAITING: usize = 64;
/// A player's clients on one server. The newest ones win.
const CLIENTS_PER_PLAYER: usize = 4;
const RETRY: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Listeners {
    next_id: u64,
    by_player: HashMap<i64, Vec<(u64, mpsc::Sender<SocialEvent>)>>,
}

impl Listeners {
    fn deliver(&mut self, to: &[i64], event: &SocialEvent) {
        for player in to {
            if let Some(clients) = self.by_player.get_mut(player) {
                clients.retain(|(_, client)| client.try_send(event.clone()).is_ok());
            }
        }
    }
}

type Shared = Arc<Mutex<Listeners>>;

/// The post office. Clones share it.
#[derive(Clone)]
pub struct Post {
    listeners: Shared,
    line: Option<Arc<Line>>,
}

/// The connection to the other servers.
struct Line {
    pool: PgPool,
    /// The notification channel, once this server hears it.
    channel: watch::Receiver<Option<String>>,
    task: AbortHandle,
}

impl Drop for Line {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// What travels between servers. A notification holds less than 8000 bytes.
#[derive(Serialize, Deserialize)]
struct Letter {
    to: Vec<i64>,
    /// The encoded [`SocialEvent`]. A server that does not know its kind yet
    /// still passes it on.
    event: String,
}

impl Post {
    /// Must run inside a Tokio runtime. Without a pool, only players of this
    /// server hear each other.
    pub fn new(pool: Option<PgPool>) -> Self {
        let listeners = Shared::default();
        let line = pool.map(|pool| {
            let (heard, channel) = watch::channel(None);
            // Listening holds a connection for good, so it has its own.
            let own = PgPoolOptions::new()
                .max_connections(1)
                .connect_lazy_with((*pool.connect_options()).clone());
            let task = tokio::spawn(receive(own, listeners.clone(), heard)).abort_handle();
            Arc::new(Line {
                pool,
                channel,
                task,
            })
        });
        Self { listeners, line }
    }

    /// Show `event` to these players, if they are listening anywhere.
    pub async fn send(&self, to: Vec<i64>, event: &SocialEvent) -> Result<(), sqlx::Error> {
        let Some(line) = &self.line else {
            self.listeners.lock().unwrap().deliver(&to, event);
            return Ok(());
        };
        let event = BASE64.encode(event.encode_to_vec());
        let letter = serde_json::to_string(&Letter { to, event }).expect("plain data");
        sqlx::query("SELECT pg_notify('social_' || current_schema(), $1)")
            .bind(letter)
            .execute(&line.pool)
            .await?;
        Ok(())
    }

    /// Everything sent to `player` from now on. Resolves once this server
    /// hears the others.
    pub async fn listen(&self, player: i64) -> Listening {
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
async fn receive(pool: PgPool, listeners: Shared, heard: watch::Sender<Option<String>>) {
    loop {
        let e = match receive_until_failure(&pool, &listeners, &heard).await {
            Ok(never) => match never {},
            Err(e) => e,
        };
        tracing::warn!(error = %e, "cannot hear the other servers");
        tokio::time::sleep(RETRY).await;
    }
}

async fn receive_until_failure(
    pool: &PgPool,
    listeners: &Shared,
    heard: &watch::Sender<Option<String>>,
) -> Result<std::convert::Infallible, sqlx::Error> {
    // Notifications reach the whole database, so servers with tables in
    // different schemas need different channels.
    let channel: String = sqlx::query_scalar("SELECT 'social_' || current_schema()")
        .fetch_one(pool)
        .await?;
    let mut line = PgListener::connect_with(pool).await?;
    line.listen(&channel).await?;
    heard.send_replace(Some(channel));
    loop {
        // Connects again by itself after a failure.
        let notification = line.recv().await?;
        let letter = serde_json::from_str::<Letter>(notification.payload()).ok();
        let opened = letter.and_then(|Letter { to, event }| {
            let event = BASE64.decode(event).ok()?;
            Some((to, SocialEvent::decode(&*event).ok()?))
        });
        match opened {
            Some((to, event)) => listeners.lock().unwrap().deliver(&to, &event),
            None => tracing::warn!("unreadable event from another server"),
        }
    }
}

/// The events of one client. Dropping it ends the listening.
pub struct Listening {
    listeners: Shared,
    player: i64,
    id: u64,
    events: mpsc::Receiver<SocialEvent>,
}

impl Stream for Listening {
    type Item = SocialEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<SocialEvent>> {
        self.events.poll_recv(cx)
    }
}

impl Drop for Listening {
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
        let post = Post::new(None);
        let event = SocialEvent::default();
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
