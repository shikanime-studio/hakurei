//! The rooms this server is running.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kameo::actor::{ActorRef, Spawn as _};
use kameo::error::SendError;
use sqlx::PgPool;
use tokio::sync::{OnceCell, watch};
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::WatchStream;

use crate::actor::{Ask, RoomActor, RoomArgs, StateOf, store_failed};
use crate::cluster::Cluster;
use crate::follow::Updates;
use crate::room::{Command, Game, Room as _, RoomError};
use crate::store::Store;

/// A room leaves memory after this long without a request or a subscriber.
const IDLE_AFTER: Duration = Duration::from_secs(30 * 60);
const SWEEP_EVERY: Duration = Duration::from_secs(60);

/// A room that is in memory.
struct Running<G: Game> {
    actor: ActorRef<RoomActor<G>>,
    view: watch::Receiver<Arc<StateOf<G>>>,
    last_used: Arc<Mutex<Instant>>,
    /// The claim this server made when it loaded the room.
    claim: i64,
}

impl<G: Game> Clone for Running<G> {
    fn clone(&self) -> Self {
        Self {
            actor: self.actor.clone(),
            view: self.view.clone(),
            last_used: self.last_used.clone(),
            claim: self.claim,
        }
    }
}

/// A live view of a room: its current state, then every saved change. While it
/// is held, the room stays in memory.
pub struct View<S> {
    pub state: watch::Receiver<Arc<S>>,
    _in_use: Arc<Mutex<Instant>>,
}

struct Inner<G: Game> {
    store: Store<G>,
    cluster: Cluster,
    /// One cell per room, so concurrent requests load a room once and a slow
    /// load holds up only its own room.
    running: Mutex<HashMap<u64, Arc<OnceCell<Running<G>>>>>,
}

/// Starts rooms and passes commands to them, loading saved rooms on demand. It
/// answers for any room it is asked about; the [`Cluster`] decides which ones it
/// should be asked about. Clones share the rooms.
pub struct Rooms<G: Game> {
    inner: Arc<Inner<G>>,
}

impl<G: Game> Clone for Rooms<G> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

type Result<T, G> = std::result::Result<T, RoomError<<G as Game>::Error>>;

impl<G: Game> Rooms<G> {
    /// Must run inside a Tokio runtime. Without a pool, a room is gone once it
    /// leaves memory.
    pub fn new(game: G, pool: Option<PgPool>, cluster: Cluster) -> Self {
        let inner = Arc::new(Inner {
            store: Store::new(game, pool),
            cluster: cluster.clone(),
            running: Mutex::default(),
        });
        let weak = Arc::downgrade(&inner);
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(SWEEP_EVERY);
            for n in 0u64.. {
                ticks.tick().await;
                let Some(inner) = weak.upgrade() else { break };
                unload_idle(&inner, IDLE_AFTER).await;
                if n % 60 == 0 {
                    if let Err(e) = inner.store.delete_abandoned().await {
                        tracing::warn!(error = %e, "could not delete abandoned rooms");
                    }
                }
            }
        });
        let weak = Arc::downgrade(&inner);
        tokio::spawn(async move {
            loop {
                cluster.next_beat().await;
                let Some(inner) = weak.upgrade() else { break };
                unload_moved(&inner).await;
            }
        });
        Self { inner }
    }

    /// Save and start a room, and settle `effect` with it. Returns its id.
    pub async fn create(&self, room: G::Room, effect: Option<G::Effect>) -> Result<u64, G> {
        // Random, so that ids need no coordination between servers and knowing
        // one means being told. The top bit stays clear for Postgres.
        let id = rand::random_range(1..=i64::MAX as u64);
        let claim = rand::random();
        let store = &self.inner.store;
        store
            .create(id, claim, &room, effect.as_ref())
            .await
            .map_err(|e| store_failed(id, e))?;
        if let Some(effect) = &effect {
            store.game.settled(&room, effect);
        }
        // Another owner loads it with the first request.
        if self.inner.cluster.is_mine(id) {
            let running = self.start(id, room, 0, claim);
            self.inner
                .running
                .lock()
                .unwrap()
                .insert(id, Arc::new(OnceCell::from(running)));
        }
        Ok(id)
    }

    /// The saved state of a room, without making this server its owner. `None`
    /// if there is no such room, or no database.
    pub async fn peek(&self, id: u64) -> Result<Option<StateOf<G>>, G> {
        let state = self.inner.store.read(id).await;
        state.map_err(|e| store_failed(id, e))
    }

    /// A live view of a room.
    pub async fn view(&self, id: u64) -> Result<View<StateOf<G>>, G> {
        let running = self.running(id).await?;
        Ok(View {
            state: running.view,
            _in_use: running.last_used,
        })
    }

    /// The states of a room as messages for a client: the current one, then
    /// every saved change. Ends when the room leaves this server, see
    /// [`follow`](crate::follow::follow).
    pub async fn updates<T: 'static>(
        &self,
        id: u64,
        message: impl Fn(&StateOf<G>) -> T + Send + 'static,
    ) -> Result<Updates<T>, G> {
        let view = self.view(id).await?;
        // A slow client skips to the newest state instead of falling behind.
        let updates = WatchStream::new(view.state.clone()).map(move |state| {
            let _keep_in_memory = &view;
            Ok(message(&state))
        });
        Ok(Box::pin(updates))
    }

    /// Let a room carry out a command. The answer comes after the change is
    /// saved.
    ///
    /// While a room moves, two servers can hold it for up to a second. A change
    /// to the older copy is then made again on the newer one, but a refusal can
    /// still come from the older copy.
    pub async fn ask<C: Command<G>>(&self, id: u64, command: C) -> Result<C::Reply, G> {
        // A room can be unloaded or claimed elsewhere between finding it and
        // asking it. The command then had no effect, so asking again is safe.
        for _ in 0..3 {
            let running = self.running(id).await?;
            match running.actor.ask(Ask(command.clone())).send().await {
                Ok(reply) => return Ok(reply),
                Err(SendError::HandlerError(RoomError::Moved)) => self.forget(id, &running),
                Err(SendError::HandlerError(e)) => return Err(e),
                Err(SendError::ActorNotRunning(_) | SendError::ActorStopped) => {
                    self.forget(id, &running);
                }
                Err(e) => return Err(RoomError::Unavailable(e.to_string())),
            }
        }
        Err(RoomError::Unavailable("it is restarting".into()))
    }

    /// Drop `old` from memory, unless the room has been loaded again since.
    fn forget(&self, id: u64, old: &Running<G>) {
        let mut running = self.inner.running.lock().unwrap();
        let current = running.get(&id).and_then(|c| c.get());
        if current.is_some_and(|r| r.actor.id() == old.actor.id()) {
            running.remove(&id);
        }
    }

    async fn running(&self, id: u64) -> Result<Running<G>, G> {
        let cell = {
            let mut running = self.inner.running.lock().unwrap();
            if running
                .get(&id)
                .and_then(|c| c.get())
                .is_some_and(|r| !r.actor.is_alive())
            {
                running.remove(&id);
            }
            running.entry(id).or_default().clone()
        };
        let loaded = cell
            .get_or_try_init(|| async {
                let claim = rand::random();
                let (room, revision) = self
                    .inner
                    .store
                    .claim(id, claim)
                    .await
                    .map_err(|e| store_failed(id, e))?
                    .ok_or(RoomError::NotFound(id))?;
                Ok(self.start(id, room, revision, claim))
            })
            .await;
        match loaded {
            Ok(running) => {
                *running.last_used.lock().unwrap() = Instant::now();
                Ok(running.clone())
            }
            Err(e) => {
                let mut running = self.inner.running.lock().unwrap();
                if running
                    .get(&id)
                    .is_some_and(|c| Arc::ptr_eq(c, &cell) && !c.initialized())
                {
                    running.remove(&id);
                }
                Err(e)
            }
        }
    }

    fn start(&self, id: u64, room: G::Room, revision: u64, claim: i64) -> Running<G> {
        let (publish, view) = watch::channel(Arc::new(room.state().clone()));
        let actor = RoomActor::spawn(RoomArgs {
            id,
            room,
            revision,
            store: self.inner.store.clone(),
            view: publish,
        });
        Running {
            actor,
            view,
            last_used: Arc::new(Mutex::new(Instant::now())),
            claim,
        }
    }

    #[cfg(test)]
    async fn unload_all(&self) {
        unload_idle(&self.inner, Duration::ZERO).await;
    }

    #[cfg(test)]
    fn in_memory(&self) -> usize {
        self.inner.running.lock().unwrap().len()
    }
}

/// Stop the rooms that nobody used for `idle_after`.
async fn unload_idle<G: Game>(inner: &Inner<G>, idle_after: Duration) {
    unload(inner, |_, running| {
        Arc::strong_count(&running.last_used) == 1
            && running.last_used.lock().unwrap().elapsed() >= idle_after
    })
    .await;
}

/// Stop the rooms that belong to another server now, or that were given up,
/// even while someone watches. That ends their streams, which then continue from the new owner.
///
/// Servers can disagree for a moment about who owns a room, and another one
/// may have claimed it and given it back. The claims tell which copies are out
/// of date because of that.
async fn unload_moved<G: Game>(inner: &Inner<G>) {
    let claims = {
        let running = inner.running.lock().unwrap();
        let claim = |(id, cell): (&u64, &Arc<OnceCell<Running<G>>>)| Some((*id, cell.get()?.claim));
        running.iter().filter_map(claim).collect::<HashMap<_, _>>()
    };
    if claims.is_empty() {
        return;
    }
    let lost = inner.store.lost(&claims).await.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "could not check the claims");
        HashSet::new()
    });
    unload(inner, |id, running| {
        let lost = lost.contains(&id) && claims.get(&id) == Some(&running.claim);
        lost || !inner.cluster.is_mine(id)
    })
    .await;
}

/// Stop the rooms that match. Everything they answered is saved, so they can
/// be loaded again, here or elsewhere.
async fn unload<G: Game>(inner: &Inner<G>, matches: impl Fn(u64, &Running<G>) -> bool) {
    let mut stopped = Vec::new();
    inner.running.lock().unwrap().retain(|id, cell| {
        let Some(running) = cell.get() else {
            return true;
        };
        let matches = matches(*id, running);
        if matches {
            stopped.push(running.actor.clone());
        }
        !matches
    });
    for actor in stopped {
        let _ = actor.stop_gracefully().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{Room, Step};
    use crate::store::StoreError;
    use sqlx::PgConnection;

    /// Counts what it is told to add.
    #[derive(Clone)]
    struct Counter(u32);

    impl Room for Counter {
        const TABLE: &'static str = "counter";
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

    struct Counting;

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
        ) -> std::result::Result<(), StoreError<String>> {
            Ok(())
        }
    }

    #[derive(Clone)]
    struct Add(u32);

    impl Command<Counting> for Add {
        type Reply = u32;

        fn apply(
            self,
            _: &Counting,
            room: &mut Counter,
        ) -> std::result::Result<Step<u32, ()>, String> {
            room.0 += self.0;
            Ok(Step::Changed(room.0, None))
        }
    }

    #[tokio::test]
    async fn idle_rooms_leave_memory_and_watched_ones_stay() {
        let rooms = Rooms::new(Counting, None, Cluster::alone());
        let watched = rooms.create(Counter(0), None).await.unwrap();
        let idle = rooms.create(Counter(0), None).await.unwrap();
        let view = rooms.view(watched).await.unwrap();
        assert!(rooms.view(watched ^ idle).await.is_err());
        assert_eq!(rooms.in_memory(), 2, "a failed lookup leaves nothing");

        rooms.unload_all().await;
        assert_eq!(rooms.in_memory(), 1);
        // Without a database, an unloaded room is gone.
        let gone = rooms.ask(idle, Add(1)).await;
        assert_eq!(gone, Err(RoomError::NotFound(idle)));
        assert_eq!(rooms.ask(watched, Add(1)).await, Ok(1));
        assert_eq!(**view.state.borrow(), 1);
        drop(view);
        rooms.unload_all().await;
        assert_eq!(rooms.in_memory(), 0);
    }
}
