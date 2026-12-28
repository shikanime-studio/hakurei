//! The room actor (ADR-003, ADR-0010): one per room, sole owner of its state.
//!
//! It lets the game change a copy of the room, saves the copy, and only then
//! shows it to anyone. A room can therefore stop anywhere and continue from its
//! row, on this server or another one.
//!
//! So it does not repair itself. When the game panics, or the database does not
//! say whether a change is saved, the actor fails, and its [`Keeper`] starts it
//! again from the row (ADR-0017). Requests and watchers stay with it meanwhile.

use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kameo::actor::{ActorId, ActorRef, Spawn as _, WeakActorRef};
use kameo::error::{ActorStopReason, Infallible};
use kameo::mailbox::{MailboxReceiver, Signal};
use kameo::message::{Context, Message};
use kameo::supervision::RestartPolicy;
use opentelemetry::global;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::room::{Command, Game, Room, RoomError, Step};
use crate::store::{Store, StoreError};

/// Pause before a room that starts again asks the database once more.
const RETRY_DELAY: Duration = Duration::from_millis(500);
/// A room may fail this often without `CALM` in between. Then it is broken.
const RESTARTS: u32 = 5;
const CALM: Duration = Duration::from_secs(30);
/// How long a broken room rests before a request may load it again.
const REST: Duration = Duration::from_secs(30);

pub(crate) type StateOf<G> = <<G as Game>::Room as Room>::State;

/// What stays the same while the actor of a room fails and starts again.
pub(crate) struct Slot<G: Game> {
    id: u64,
    /// The claim this server made when it loaded the room.
    pub claim: i64,
    store: Store<G>,
    /// What the actor starts with. After that the database knows better. Without
    /// a database, this follows every change.
    kept: Mutex<Option<(G::Room, u64)>>,
    /// Where the actor publishes each saved state. Gone once the room stops for
    /// good, which ends the streams that show it.
    view: Mutex<Option<watch::Sender<Arc<StateOf<G>>>>>,
    broken: Mutex<Option<Instant>>,
}

impl<G: Game> Slot<G> {
    /// Whether the room failed too often, just now.
    pub fn is_broken(&self) -> bool {
        let broken = self.broken.lock().unwrap();
        broken.is_some_and(|since| since.elapsed() < REST)
    }

    /// The last saved room. `None` if it belongs to another server now.
    async fn saved(&self) -> Option<(G::Room, u64)> {
        if !self.store.is_lasting() {
            return self.kept.lock().unwrap().clone();
        }
        if let Some(first) = self.kept.lock().unwrap().take() {
            return Some(first);
        }
        // Not a failure each time: a supervisor starts its actor again at once,
        // and a database needs longer than that to come back.
        loop {
            match self.store.reclaim(self.id, self.claim).await {
                Ok(saved) => return saved,
                Err(e) => tracing::warn!(room = self.id, error = %e, "waiting to load the room"),
            }
            tokio::time::sleep(RETRY_DELAY).await;
        }
    }

    fn publish(&self, room: &G::Room) {
        if let Some(view) = &*self.view.lock().unwrap() {
            view.send_replace(Arc::new(room.state().clone()));
        }
    }
}

/// Supervises one room, and ends with it.
///
/// Each room has its own, because Kameo never forgets the children of a
/// supervisor, not even those that stopped.
pub(crate) struct Keeper<G: Game> {
    slot: Arc<Slot<G>>,
}

impl<G: Game> kameo::Actor for Keeper<G> {
    type Args = Arc<Slot<G>>;
    type Error = Infallible;

    async fn on_start(slot: Self::Args, _: ActorRef<Self>) -> Result<Self, Infallible> {
        Ok(Self { slot })
    }

    /// Only called when the room does not start again.
    async fn on_link_died(
        &mut self,
        _: WeakActorRef<Self>,
        _: ActorId,
        reason: ActorStopReason,
    ) -> Result<ControlFlow<ActorStopReason>, Infallible> {
        if !reason.is_normal() {
            tracing::error!(room = self.slot.id, %reason, "the room is broken");
            count("gameserver.broken_rooms");
            *self.slot.broken.lock().unwrap() = Some(Instant::now());
        }
        Ok(ControlFlow::Break(ActorStopReason::Normal))
    }

    async fn on_stop(
        &mut self,
        _: WeakActorRef<Self>,
        _: ActorStopReason,
    ) -> Result<(), Infallible> {
        self.slot.view.lock().unwrap().take();
        Ok(())
    }
}

/// A room that runs. The reference to its actor stays valid while the actor
/// fails and starts again.
pub(crate) struct Started<G: Game> {
    pub slot: Arc<Slot<G>>,
    /// Stopping it, or dropping it, stops the room.
    pub keeper: ActorRef<Keeper<G>>,
    pub actor: ActorRef<RoomActor<G>>,
    pub view: watch::Receiver<Arc<StateOf<G>>>,
}

impl<G: Game> Clone for Started<G> {
    fn clone(&self) -> Self {
        Self {
            slot: self.slot.clone(),
            keeper: self.keeper.clone(),
            actor: self.actor.clone(),
            view: self.view.clone(),
        }
    }
}

/// Run a room that this server has just claimed.
pub(crate) async fn start<G: Game>(
    id: u64,
    claim: i64,
    store: Store<G>,
    room: G::Room,
    revision: u64,
) -> Started<G> {
    let (publish, view) = watch::channel(Arc::new(room.state().clone()));
    let slot = Arc::new(Slot {
        id,
        claim,
        store,
        kept: Mutex::new(Some((room, revision))),
        view: Mutex::new(Some(publish)),
        broken: Mutex::default(),
    });
    let keeper = Keeper::spawn(slot.clone());
    let args = slot.clone();
    let actor = RoomActor::supervise_with(&keeper, move || args.clone())
        .restart_policy(RestartPolicy::Transient)
        .restart_limit(RESTARTS, CALM)
        .spawn()
        .await;
    Started {
        slot,
        keeper,
        actor,
        view,
    }
}

pub(crate) struct RoomActor<G: Game> {
    slot: Arc<Slot<G>>,
    /// The room and its revision, or `None` once another server owns it.
    room: Option<(G::Room, u64)>,
    /// When the room acts by itself.
    due: Option<Instant>,
    /// Why this actor cannot go on.
    failure: Option<Failure>,
}

/// The room in memory may not be the saved one.
#[derive(Debug, Clone)]
pub(crate) struct Failure(#[allow(dead_code, reason = "Kameo logs it")] String);

impl<G: Game> kameo::Actor for RoomActor<G> {
    type Args = Arc<Slot<G>>;
    type Error = Failure;

    async fn on_start(slot: Self::Args, _: ActorRef<Self>) -> Result<Self, Failure> {
        let room = slot.saved().await;
        let mut actor = Self {
            slot,
            room,
            due: None,
            failure: None,
        };
        if let Some((room, _)) = &actor.room {
            actor.slot.publish(room);
        }
        // A room loaded while it waited for its timer has to continue.
        actor.set_timer();
        Ok(actor)
    }

    /// The next request, unless the room acts before. The timer is here and not
    /// in a message to itself, because an actor that started again cannot reach
    /// itself: Kameo's weak references lead to its first incarnation only.
    async fn next(
        &mut self,
        _: WeakActorRef<Self>,
        mailbox: &mut MailboxReceiver<Self>,
    ) -> Result<Option<Signal<Self>>, Failure> {
        loop {
            if let Some(failure) = self.failure.take() {
                return Err(failure);
            }
            if self.room.is_none() {
                // That also ends the streams that show this room.
                return Ok(Some(Signal::Stop));
            }
            let due = self.due;
            let time_up = async {
                match due {
                    Some(due) => tokio::time::sleep_until(due).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                signal = mailbox.recv() => return Ok(signal),
                () = time_up => self.act().await?,
            }
        }
    }
}

/// A command on its way to a room.
pub(crate) struct Ask<C> {
    pub command: C,
    /// When the one who asked stops waiting. A command that is still in the queue
    /// then must not surprise them later.
    pub until: Instant,
}

impl<G: Game, C: Command<G>> Message<Ask<C>> for RoomActor<G> {
    type Reply = Result<C::Reply, RoomError<G::Error>>;

    async fn handle(
        &mut self,
        Ask { command, until }: Ask<C>,
        _: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        if Instant::now() >= until {
            return Err(RoomError::Unavailable("it was busy for too long".into()));
        }
        let (room, _) = self.room.as_ref().ok_or(RoomError::Moved)?;
        let mut next = room.clone();
        let step = command.apply(&self.slot.store.game, &mut next);
        match step.map_err(RoomError::Refused)? {
            Step::Unchanged(reply) => Ok(reply),
            Step::Changed(reply, effect) => {
                self.save(next, effect).await?;
                Ok(reply)
            }
        }
    }
}

impl<G: Game> RoomActor<G> {
    /// The timer ran out.
    async fn act(&mut self) -> Result<(), Failure> {
        let Some((room, _)) = &self.room else {
            return Ok(());
        };
        let mut next = room.clone();
        let effect = self.slot.store.game.on_timer(&mut next);
        match self.save(next, effect).await {
            // The new owner has a timer of its own.
            Ok(()) | Err(RoomError::Moved) => Ok(()),
            // Nobody waits for an answer, so nobody else would try again.
            Err(e) => Err(Failure(format!("timer: {e}"))),
        }
    }

    /// Make `next` the room: save it, then publish it. If it cannot be saved,
    /// nothing changes.
    async fn save(
        &mut self,
        next: G::Room,
        effect: Option<G::Effect>,
    ) -> Result<(), RoomError<G::Error>> {
        let (room, revision) = self.room.as_ref().ok_or(RoomError::Moved)?;
        let store = &self.slot.store;
        let setup_changed = next.setup() != room.setup();
        let saved = store
            .save(
                self.slot.id,
                *revision,
                &next,
                setup_changed,
                effect.as_ref(),
            )
            .await;
        match saved {
            Ok(()) => {
                if let Some(effect) = &effect {
                    store.game.settled(&next, effect);
                }
                let saved = (next, revision + 1);
                if !store.is_lasting() {
                    *self.slot.kept.lock().unwrap() = Some(saved.clone());
                }
                self.slot.publish(&saved.0);
                self.room = Some(saved);
                self.set_timer();
                Ok(())
            }
            Err(StoreError::Conflict) => {
                // Another server owns the room now.
                self.room = None;
                Err(RoomError::Moved)
            }
            Err(e) => {
                if let StoreError::Database(e) = &e {
                    // The change may be saved or not. Only the row knows.
                    self.failure = Some(Failure(format!("save: {e}")));
                }
                Err(store_failed(self.slot.id, e))
            }
        }
    }

    /// Ask the game when the room acts next. Replaces the timer that was set
    /// before.
    fn set_timer(&mut self) {
        let room = self.room.as_ref();
        let delay = room.and_then(|(room, _)| self.slot.store.game.timer(room));
        self.due = delay.and_then(|delay| Instant::now().checked_add(delay));
    }
}

fn count(what: &'static str) {
    let meter = global::meter("gameserver");
    meter.u64_counter(what).build().add(1, &[]);
}

/// What a failed store means for the one who asked.
pub(crate) fn store_failed<E: std::fmt::Display>(id: u64, e: StoreError<E>) -> RoomError<E> {
    if let StoreError::Refused(e) = e {
        return RoomError::Refused(e);
    }
    tracing::error!(room = id, error = %e, "room store failed");
    count("gameserver.storage_errors");
    RoomError::Unavailable("storage failed".into())
}
