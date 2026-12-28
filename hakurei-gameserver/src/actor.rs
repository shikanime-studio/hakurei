//! The room actor (ADR-003, ADR-0010): one per room, sole owner of its state.
//!
//! It lets the game change a copy of the room, saves the copy, and only then
//! shows it to anyone. A room can therefore stop anywhere and continue from its
//! row, on this server or another one.

use std::sync::Arc;
use std::time::Duration;

use kameo::actor::{ActorRef, WeakActorRef};
use kameo::error::Infallible;
use kameo::message::{Context, Message};
use opentelemetry::global;
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::room::{Command, Game, Room, RoomError, Step};
use crate::store::{Store, StoreError};

/// How long the actor waits before it repeats a timer's change that it could
/// not save.
const RETRY_DELAY: Duration = Duration::from_secs(1);

pub(crate) type StateOf<G> = <<G as Game>::Room as Room>::State;

pub(crate) struct RoomArgs<G: Game> {
    pub id: u64,
    pub room: G::Room,
    pub revision: u64,
    pub store: Store<G>,
    /// Where the actor publishes each saved state.
    pub view: watch::Sender<Arc<StateOf<G>>>,
}

pub(crate) struct RoomActor<G: Game> {
    args: RoomArgs<G>,
    me: WeakActorRef<Self>,
    timer: Option<AbortHandle>,
}

impl<G: Game> kameo::Actor for RoomActor<G> {
    type Args = RoomArgs<G>;
    type Error = Infallible;

    async fn on_start(args: Self::Args, me: ActorRef<Self>) -> Result<Self, Infallible> {
        let mut actor = Self {
            args,
            me: me.downgrade(),
            timer: None,
        };
        // A room loaded while it waited for its timer has to continue.
        actor.set_timer(Duration::ZERO);
        Ok(actor)
    }
}

impl<G: Game> Drop for RoomActor<G> {
    fn drop(&mut self) {
        if let Some(timer) = &self.timer {
            timer.abort();
        }
    }
}

/// A command on its way to a room.
#[derive(Clone)]
pub(crate) struct Ask<C>(pub C);

impl<G: Game, C: Command<G>> Message<Ask<C>> for RoomActor<G> {
    type Reply = Result<C::Reply, RoomError<G::Error>>;

    async fn handle(
        &mut self,
        Ask(command): Ask<C>,
        _: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let mut next = self.args.room.clone();
        let step = command.apply(&self.args.store.game, &mut next);
        match step.map_err(RoomError::Refused)? {
            Step::Unchanged(reply) => Ok(reply),
            Step::Changed(reply, effect) => {
                self.save(next, effect).await?;
                Ok(reply)
            }
        }
    }
}

/// The timer that was set at this revision ran out.
struct TimeUp {
    revision: u64,
}

impl<G: Game> Message<TimeUp> for RoomActor<G> {
    type Reply = ();

    async fn handle(&mut self, message: TimeUp, _: &mut Context<Self, ()>) {
        // The room moved on in the meantime, and has a new timer.
        if message.revision != self.args.revision {
            return;
        }
        let mut next = self.args.room.clone();
        let effect = self.args.store.game.on_timer(&mut next);
        match self.save(next, effect).await {
            // The new owner has a timer of its own.
            Ok(()) | Err(RoomError::Moved) => {}
            Err(e) => {
                tracing::warn!(room = self.args.id, error = %e, "timer not saved; will retry");
                self.set_timer(RETRY_DELAY);
            }
        }
    }
}

impl<G: Game> RoomActor<G> {
    /// Make `next` the room: save it, then publish it. If it cannot be saved,
    /// nothing changes.
    async fn save(
        &mut self,
        next: G::Room,
        effect: Option<G::Effect>,
    ) -> Result<(), RoomError<G::Error>> {
        let RoomArgs {
            id,
            room,
            revision,
            store,
            ..
        } = &self.args;
        let setup_changed = next.setup() != room.setup();
        let saved = store
            .save(*id, *revision, &next, setup_changed, effect.as_ref())
            .await;
        match saved {
            Ok(()) => {
                if let Some(effect) = &effect {
                    store.game.settled(&next, effect);
                }
                let state = Arc::new(next.state().clone());
                self.args.room = next;
                self.args.revision += 1;
                self.args.view.send_replace(state);
                self.set_timer(Duration::ZERO);
                Ok(())
            }
            Err(StoreError::Conflict) => {
                // Another server owns the room now, or our last save went
                // through without us hearing of it. Either way this copy is
                // out of date. Stopping also ends the streams that show it.
                let me = self.me.clone();
                tokio::spawn(async move {
                    if let Some(me) = me.upgrade() {
                        let _ = me.stop_gracefully().await;
                    }
                });
                Err(RoomError::Moved)
            }
            Err(e) => Err(store_failed(*id, e)),
        }
    }

    /// Ask the game when the room acts next, but not before `at_least` has
    /// passed. Replaces the timer that was set before.
    fn set_timer(&mut self, at_least: Duration) {
        if let Some(old) = self.timer.take() {
            old.abort();
        }
        let Some(delay) = self.args.store.game.timer(&self.args.room) else {
            return;
        };
        let me = self.me.clone();
        let revision = self.args.revision;
        let timer = tokio::spawn(async move {
            tokio::time::sleep(delay.max(at_least)).await;
            // Gone when the room was unloaded meanwhile; loading it again sets
            // the timer again.
            if let Some(me) = me.upgrade() {
                let _ = me.tell(TimeUp { revision }).await;
            }
        });
        self.timer = Some(timer.abort_handle());
    }
}

/// What a failed store means for the one who asked.
pub(crate) fn store_failed<E: std::fmt::Display>(id: u64, e: StoreError<E>) -> RoomError<E> {
    if let StoreError::Refused(e) = e {
        return RoomError::Refused(e);
    }
    tracing::error!(room = id, error = %e, "room store failed");
    global::meter("gameserver")
        .u64_counter("gameserver.storage_errors")
        .build()
        .add(1, &[]);
    RoomError::Unavailable("storage failed".into())
}
