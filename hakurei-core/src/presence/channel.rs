//! The `Channel` actor: a classic MMORPG channel that owns one Phoenix-Presence
//! instance (ADR-003).
//!
//! A `Channel` is the unit a `Client` joins. It wraps a supervised `Presence`
//! child, a `kameo_actors::pubsub` actor for fan-out, and (task-locally) a
//! `kameo_actors::scheduler::Scheduler` driving per-session liveness probes.
//! Presence deltas committed by the `Presence` child arrive as `BroadcastDelta`
//! and are relayed to every subscriber.

use kameo::actor::{ActorRef, Spawn};
use kameo::error::Infallible;
use kameo::message::{Context, Message};
use kameo::messages;
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use kameo_actors::DeliveryStrategy;
use kameo_actors::pubsub::{PubSub, Publish, Subscribe as PubSubSubscribe};

use crate::presence::{
    Broadcast, DiffResult, List, ListDiffSince, PresenceList, Subscribe, Track, Tracked, Untrack,
};

/// A classic MMORPG channel: a named space that owns one presence instance.
#[derive(Debug)]
pub struct Channel {
    id: String,
    presence: ActorRef<crate::presence::Presence>,
    /// Internal pubsub actor fanning `Broadcast`s to subscribers.
    pubsub: ActorRef<PubSub<Broadcast>>,
    /// Monotonic per-channel revision, bumped on every broadcast (used by the
    /// gRPC `Snapshot`/watch stream).
    tick: u64,
}

#[messages]
impl Channel {
    /// Current per-channel revision (the gRPC `World.tick`).
    #[message]
    pub fn snapshot(&self) -> u64 {
        self.tick
    }
}

impl Message<Track> for Channel {
    type Reply = Tracked;
    async fn handle(&mut self, msg: Track, _ctx: &mut Context<Self, Tracked>) -> Tracked {
        self.presence.ask(msg).await.unwrap()
    }
}

impl Message<Untrack> for Channel {
    type Reply = ();
    async fn handle(&mut self, msg: Untrack, _ctx: &mut Context<Self, ()>) {
        let _ = self.presence.tell(msg).await;
    }
}

impl Message<List> for Channel {
    type Reply = PresenceList;
    async fn handle(&mut self, _msg: List, _ctx: &mut Context<Self, PresenceList>) -> PresenceList {
        self.presence.ask(List).await.unwrap()
    }
}

impl Message<ListDiffSince> for Channel {
    type Reply = DiffResult;
    async fn handle(
        &mut self,
        msg: ListDiffSince,
        _ctx: &mut Context<Self, DiffResult>,
    ) -> DiffResult {
        self.presence.ask(msg).await.unwrap()
    }
}

/// A presence delta emitted by the `Presence` child; the `Channel` relays it to
/// every subscriber through its internal pubsub (and bumps the channel tick).
pub struct BroadcastDelta {
    pub diff: crate::presence::PresenceDiff,
    pub rev: u64,
}

impl Message<BroadcastDelta> for Channel {
    type Reply = ();
    async fn handle(&mut self, msg: BroadcastDelta, _ctx: &mut Context<Self, ()>) {
        self.tick = self.tick.wrapping_add(1);
        let _ = self
            .pubsub
            .tell(Publish(Broadcast {
                diff: msg.diff,
                rev: msg.rev,
            }))
            .await;
    }
}

/// Boundary `Subscribe`: forward the subscriber (an actor that handles
/// `Broadcast`) into the internal pubsub.
impl<A> Message<Subscribe<A>> for Channel
where
    A: kameo::Actor + Message<Broadcast>,
{
    type Reply = ();
    async fn handle(&mut self, msg: Subscribe<A>, _ctx: &mut Context<Self, ()>) {
        let _ = self.pubsub.tell(PubSubSubscribe(msg.0)).await;
    }
}

impl kameo::Actor for Channel {
    type Args = String;
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::OneForOne
    }

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        // Owned presence instance (supervised child of this channel).
        let presence = crate::presence::Presence::supervise(&actor_ref, actor_ref.clone())
            .restart_policy(RestartPolicy::Permanent)
            .spawn()
            .await;
        let pubsub = PubSub::spawn(PubSub::new(DeliveryStrategy::Guaranteed));
        Ok(Channel {
            id: args,
            presence,
            pubsub,
            tick: 0,
        })
    }
}
