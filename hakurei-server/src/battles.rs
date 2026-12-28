//! The battles this server is running.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hakurei_core::world::Command;
use hakurei_core::world::types::{EntityId, KitSpec};
use kameo::actor::{ActorRef, Spawn as _};
use kameo::error::SendError;
use kameo::message::Message;
use tokio::sync::{OnceCell, watch};

use crate::accounts::Player;
use crate::battle::{
    Battle, BattleActor, BattleArgs, BattleError, BattleState, Begin, Claim, Leave, Play, Restart,
    Seat, Seats, StoryStep,
};
use crate::battle_store::{BattleStore, StoreError};
use crate::cluster::Cluster;
use crate::locations::Spot;

/// A battle leaves memory after this long without a request or a subscriber.
const IDLE_AFTER: Duration = Duration::from_secs(30 * 60);
const SWEEP_EVERY: Duration = Duration::from_secs(60);

/// A battle that is in memory.
#[derive(Clone)]
struct Running {
    actor: ActorRef<BattleActor>,
    view: watch::Receiver<Arc<BattleState>>,
    last_used: Arc<Mutex<Instant>>,
    /// The claim this server made when it loaded the battle.
    claim: i64,
}

/// A live view of a battle: its current state, then every saved change. While
/// it is held, the battle stays in memory.
pub struct BattleView {
    pub state: watch::Receiver<Arc<BattleState>>,
    _in_use: Arc<Mutex<Instant>>,
}

struct Inner {
    store: BattleStore,
    cluster: Cluster,
    ai_pace: Duration,
    /// One cell per battle, so concurrent requests load a battle once and a
    /// slow load holds up only its own battle.
    running: Mutex<HashMap<u64, Arc<OnceCell<Running>>>>,
}

/// Starts battles and passes requests to their actors, loading saved battles on
/// demand. It answers for any battle it is asked about; `cluster` decides which
/// ones it should be asked about.
#[derive(Clone)]
pub struct Battles {
    inner: Arc<Inner>,
}

impl Battles {
    pub fn new(store: BattleStore, ai_pace: Duration, cluster: Cluster) -> Self {
        let inner = Arc::new(Inner {
            store,
            cluster: cluster.clone(),
            ai_pace,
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
                        tracing::warn!(error = %e, "could not delete abandoned battles");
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

    /// Save and start a battle. Returns its id. `at` is the encounter its
    /// creator stands at and cannot leave before it ends; practice has none.
    pub async fn create(&self, mut battle: Battle, at: Option<Spot>) -> Result<u64, BattleError> {
        battle.state.encounter = at.is_some();
        // Random, so that ids need no coordination between servers and knowing
        // one means being told. The top bit stays clear for Postgres.
        let id = rand::random_range(1..=i64::MAX as u64);
        let claim = rand::random();
        self.inner
            .store
            .create(id, claim, &battle, at)
            .await
            .map_err(store_failed)?;
        // Another owner loads it with the first request.
        if self.inner.cluster.is_mine(id) {
            let running = self.start(id, battle, 0, claim);
            self.inner
                .running
                .lock()
                .unwrap()
                .insert(id, Arc::new(OnceCell::from(running)));
        }
        Ok(id)
    }

    pub async fn play(
        &self,
        id: u64,
        subject: String,
        command: Command,
    ) -> Result<bool, BattleError> {
        self.ask(id, Play { subject, command }).await
    }

    pub async fn claim(
        &self,
        id: u64,
        subject: String,
        player: Player,
        class: u32,
        kit: KitSpec,
    ) -> Result<EntityId, BattleError> {
        let claim = Claim {
            subject,
            player,
            class,
            kit,
        };
        self.ask(id, claim).await
    }

    pub async fn restart(
        &self,
        id: u64,
        subject: String,
        losses: HashMap<String, u32>,
    ) -> Result<(), BattleError> {
        self.ask(id, Restart { subject, losses }).await
    }

    /// Start a battle that waits for its creator's group.
    pub async fn begin(&self, id: u64, subject: String) -> Result<(), BattleError> {
        self.ask(id, Begin { subject }).await
    }

    /// Take a player out of a battle that others play on. False if nobody
    /// else does.
    pub async fn leave(&self, id: u64, subject: String) -> Result<bool, BattleError> {
        self.ask(id, Leave { subject }).await
    }

    /// The state of a battle that waits for its creator's group.
    pub async fn waiting(&self, id: u64) -> Result<Option<BattleState>, BattleError> {
        self.inner.store.waiting(id).await.map_err(store_failed)
    }

    pub async fn seats(&self, id: u64) -> Result<BTreeMap<EntityId, Seat>, BattleError> {
        self.ask(id, Seats).await
    }

    /// The story step whose duel this battle is, if any.
    pub async fn story_step(&self, id: u64) -> Result<Option<String>, BattleError> {
        self.ask(id, StoryStep).await
    }

    pub async fn view(&self, id: u64) -> Result<BattleView, BattleError> {
        let running = self.running(id).await?;
        Ok(BattleView {
            state: running.view,
            _in_use: running.last_used,
        })
    }

    async fn ask<M, T>(&self, id: u64, message: M) -> Result<T, BattleError>
    where
        BattleActor: Message<M, Reply = Result<T, BattleError>>,
        M: Clone + Send + Sync + 'static,
        T: Send + 'static,
    {
        // A battle can be unloaded or claimed elsewhere between finding it and
        // asking it. The message then had no effect, so asking again is safe.
        for _ in 0..3 {
            let running = self.running(id).await?;
            match running.actor.ask(message.clone()).send().await {
                Ok(reply) => return Ok(reply),
                Err(SendError::HandlerError(BattleError::Moved)) => self.forget(id, &running),
                Err(SendError::HandlerError(e)) => return Err(e),
                Err(SendError::ActorNotRunning(_) | SendError::ActorStopped) => {
                    self.forget(id, &running);
                }
                Err(e) => return Err(BattleError::Unavailable(e.to_string())),
            }
        }
        Err(BattleError::Unavailable("it is restarting".into()))
    }

    /// Drop `old` from memory, unless the battle has been loaded again since.
    fn forget(&self, id: u64, old: &Running) {
        let mut running = self.inner.running.lock().unwrap();
        let current = running.get(&id).and_then(|c| c.get());
        if current.is_some_and(|r| r.actor.id() == old.actor.id()) {
            running.remove(&id);
        }
    }

    async fn running(&self, id: u64) -> Result<Running, BattleError> {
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
                let (battle, revision) = self
                    .inner
                    .store
                    .claim(id, claim)
                    .await
                    .map_err(store_failed)?
                    .ok_or(BattleError::NotFound(id))?;
                Ok(self.start(id, battle, revision, claim))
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

    fn start(&self, id: u64, battle: Battle, revision: u64, claim: i64) -> Running {
        let (publish, view) = watch::channel(Arc::new(battle.state.clone()));
        let actor = BattleActor::spawn(BattleArgs {
            id,
            battle,
            revision,
            store: self.inner.store.clone(),
            ai_pace: self.inner.ai_pace,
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

/// Stop the battles that nobody used for `idle_after`.
async fn unload_idle(inner: &Inner, idle_after: Duration) {
    unload(inner, |_, running| {
        Arc::strong_count(&running.last_used) == 1
            && running.last_used.lock().unwrap().elapsed() >= idle_after
    })
    .await;
}

/// Stop the battles that belong to another server now, or that were given up,
/// even while someone watches. That ends their streams, which then continue from the new owner.
///
/// Servers can disagree for a moment about who owns a battle, and another one
/// may have claimed it and given it back. The claims tell which copies are out
/// of date because of that.
async fn unload_moved(inner: &Inner) {
    let claims = {
        let running = inner.running.lock().unwrap();
        let claim = |(id, cell): (&u64, &Arc<OnceCell<Running>>)| Some((*id, cell.get()?.claim));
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

/// Stop the battles that match. Everything they answered is saved, so they can
/// be loaded again, here or elsewhere.
async fn unload(inner: &Inner, matches: impl Fn(u64, &Running) -> bool) {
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

fn store_failed(e: StoreError) -> BattleError {
    if matches!(e, StoreError::Engaged) {
        return BattleError::Engaged;
    }
    tracing::error!(error = %e, "battle store failed");
    BattleError::Unavailable("storage failed".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locations::LocationStore;
    use crate::sheet::SheetStore;
    use crate::story::StoryStore;
    use hakurei_core::world::REIMU;
    use hakurei_core::world::sim::kit_for_tier;

    #[tokio::test]
    async fn idle_battles_leave_memory_and_watched_ones_stay() {
        let store = BattleStore::new(
            None,
            SheetStore::default(),
            StoryStore::default(),
            LocationStore::default(),
        );
        let battles = Battles::new(store, Duration::ZERO, Cluster::alone());
        let world = hakurei_content::find_scenario("skirmish").build().unwrap();
        let (battle, _) =
            Battle::new("skirmish", world, "a", REIMU, kit_for_tier(REIMU, 1)).unwrap();
        let watched = battles.create(battle.clone(), None).await.unwrap();
        let idle = battles.create(battle, None).await.unwrap();
        let view = battles.view(watched).await.unwrap();
        assert!(battles.view(watched ^ idle).await.is_err());
        assert_eq!(battles.in_memory(), 2, "a failed lookup leaves nothing");

        battles.unload_all().await;
        assert_eq!(battles.in_memory(), 1);
        // Without a database, an unloaded battle is gone.
        assert!(matches!(
            battles.seats(idle).await,
            Err(BattleError::NotFound(_))
        ));
        let played = battles.play(watched, "a".into(), Command::EndTurn).await;
        assert_eq!(played, Ok(true));
        assert_eq!(view.state.borrow().world.tick, 1);
        drop(view);
        battles.unload_all().await;
        assert_eq!(battles.in_memory(), 0);
    }
}
