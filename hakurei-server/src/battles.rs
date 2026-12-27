//! The battles this server is running, and how to reach any other.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hakurei_core::world::types::{EntityId, KitSpec};
use hakurei_core::world::{Command, World};
use kameo::actor::{ActorRef, Spawn as _};
use kameo::error::SendError;
use kameo::message::Message;
use tokio::sync::{OnceCell, watch};

use crate::battle::{
    Battle, BattleActor, BattleArgs, BattleError, Claim, Play, Restart, Seat, Seats,
};
use crate::battle_store::{BattleStore, StoreError};

/// A battle leaves memory after this long without a request or a subscriber.
const IDLE_AFTER: Duration = Duration::from_secs(30 * 60);
const SWEEP_EVERY: Duration = Duration::from_secs(60);

/// A battle that is in memory.
#[derive(Clone)]
struct Running {
    actor: ActorRef<BattleActor>,
    view: watch::Receiver<Arc<World>>,
    last_used: Arc<Mutex<Instant>>,
}

/// A live view of a battle: its current world, then every saved change. While
/// it is held, the battle stays in memory.
pub struct BattleView {
    pub world: watch::Receiver<Arc<World>>,
    _in_use: Arc<Mutex<Instant>>,
}

struct Inner {
    store: BattleStore,
    ai_pace: Duration,
    /// One cell per battle, so concurrent requests load a battle once and a
    /// slow load holds up only its own battle.
    running: Mutex<HashMap<u64, Arc<OnceCell<Running>>>>,
}

/// Starts battles and routes requests to them, loading saved ones on demand.
#[derive(Clone)]
pub struct Battles {
    inner: Arc<Inner>,
}

impl Battles {
    pub fn new(store: BattleStore, ai_pace: Duration) -> Self {
        let inner = Arc::new(Inner {
            store,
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
        Self { inner }
    }

    /// Save and start a battle. Returns its id.
    pub async fn create(&self, battle: Battle) -> Result<u64, BattleError> {
        // Random, so that ids need no coordination between servers and knowing
        // one means being told. The top bit stays clear for Postgres.
        let id = rand::random_range(1..=i64::MAX as u64);
        self.inner
            .store
            .create(id, &battle)
            .await
            .map_err(store_failed)?;
        let running = self.start(id, battle, 0);
        self.inner
            .running
            .lock()
            .unwrap()
            .insert(id, Arc::new(OnceCell::from(running)));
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
        class: u32,
        kit: KitSpec,
    ) -> Result<EntityId, BattleError> {
        let claim = Claim {
            subject,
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

    pub async fn seats(&self, id: u64) -> Result<BTreeMap<EntityId, Seat>, BattleError> {
        self.ask(id, Seats).await
    }

    pub async fn view(&self, id: u64) -> Result<BattleView, BattleError> {
        let running = self.running(id).await?;
        Ok(BattleView {
            world: running.view,
            _in_use: running.last_used,
        })
    }

    async fn ask<M, T>(&self, id: u64, mut message: M) -> Result<T, BattleError>
    where
        BattleActor: Message<M, Reply = Result<T, BattleError>>,
        M: Send + Sync + 'static,
        T: Send + 'static,
    {
        // A battle can be unloaded between finding it and asking it. The
        // message then comes back unread, so asking again is safe.
        for _ in 0..2 {
            let running = self.running(id).await?;
            match running.actor.ask(message).send().await {
                Ok(reply) => return Ok(reply),
                Err(SendError::HandlerError(e)) => return Err(e),
                Err(SendError::ActorNotRunning(unread)) => message = unread,
                Err(e) => return Err(BattleError::Unavailable(e.to_string())),
            }
        }
        Err(BattleError::Unavailable("it is restarting".into()))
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
                let (battle, revision) = self
                    .inner
                    .store
                    .load(id)
                    .await
                    .map_err(store_failed)?
                    .ok_or(BattleError::NotFound(id))?;
                Ok(self.start(id, battle, revision))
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

    fn start(&self, id: u64, battle: Battle, revision: u64) -> Running {
        let (publish, view) = watch::channel(Arc::new(battle.state.world.clone()));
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

/// Stop the battles that nobody used for `idle_after`. Everything they answered
/// is saved, so they can be loaded again.
async fn unload_idle(inner: &Inner, idle_after: Duration) {
    let mut idle = Vec::new();
    inner.running.lock().unwrap().retain(|_, cell| {
        let Some(running) = cell.get() else {
            return true;
        };
        let unused = Arc::strong_count(&running.last_used) == 1
            && running.last_used.lock().unwrap().elapsed() >= idle_after;
        if unused {
            idle.push(running.actor.clone());
        }
        !unused
    });
    for actor in idle {
        let _ = actor.stop_gracefully().await;
    }
}

fn store_failed(e: StoreError) -> BattleError {
    tracing::error!(error = %e, "battle store failed");
    BattleError::Unavailable("storage failed".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::SheetStore;
    use hakurei_core::world::REIMU;
    use hakurei_core::world::sim::kit_for_tier;

    #[tokio::test]
    async fn idle_battles_leave_memory_and_watched_ones_stay() {
        let store = BattleStore::new(None, SheetStore::default());
        let battles = Battles::new(store, Duration::ZERO);
        let world = hakurei_content::find_scenario("skirmish").build().unwrap();
        let (battle, _) =
            Battle::new("skirmish", world, "a", REIMU, kit_for_tier(REIMU, 1)).unwrap();
        let watched = battles.create(battle.clone()).await.unwrap();
        let idle = battles.create(battle).await.unwrap();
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
        assert_eq!(view.world.borrow().tick, 1);
        drop(view);
        battles.unload_all().await;
        assert_eq!(battles.in_memory(), 0);
    }
}
