//! Top-level supervisor: owns the whole actor tree (ADR-003).
//!
//! The `Supervisor` is the root of the presence subsystem. It spawns and keeps
//! alive one `Channel` actor per named MMORPG channel, and routes client
//! commands (track / list / subscribe) to the right channel by id. A channel
//! panic is restarted (OneForOne); losing the supervisor tears the tree down.

use std::collections::HashMap;

use kameo::Reply;
use kameo::actor::{ActorRef, Spawn, WeakActorRef};
use kameo::error::Infallible;
use kameo::message::Message;
use kameo::messages;
use kameo::prelude::ActorStopReason;
use kameo::supervision::{RestartPolicy, SupervisionStrategy};

use crate::presence::{
    Broadcast, Channel, DiffResult, List, ListDiffSince, PresenceList, PresencePayload, Subscribe,
    Track, Tracked, Untrack,
};

/// Root supervisor owning every `Channel` actor.
#[derive(Debug, Default)]
pub struct Supervisor {
    channels: HashMap<String, ActorRef<Channel>>,
}

thread_local! {
    static SUPERVISOR_SELF: std::cell::OnceCell<ActorRef<Supervisor>> =
        const { std::cell::OnceCell::new() };
}

fn self_ref() -> ActorRef<Supervisor> {
    SUPERVISOR_SELF.with(|c| c.get().expect("Supervisor not started").clone())
}

/// Spawn the root supervisor.
pub fn spawn_supervisor() -> ActorRef<Supervisor> {
    Supervisor::spawn(())
}

impl kameo::Actor for Supervisor {
    type Args = ();
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::OneForOne
    }

    async fn on_start(_: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        SUPERVISOR_SELF.with(|c| {
            let _ = c.set(actor_ref);
        });
        Ok(Supervisor::default())
    }

    async fn on_stop(
        &mut self,
        _: WeakActorRef<Self>,
        _reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        // Tear the tree down with us: stop every channel.
        for ch in self.channels.values() {
            let _ = ch.stop_gracefully();
        }
        Ok(())
    }
}

impl Supervisor {
    /// Ensure a channel with `id` exists, returning its ref (creating it
    /// supervised if missing).
    async fn ensure(&mut self, id: &str) -> ActorRef<Channel> {
        if let Some(ch) = self.channels.get(id) {
            return ch.clone();
        }
        let ch = Channel::supervise(&self_ref(), id.to_string())
            .restart_policy(RestartPolicy::Permanent)
            .spawn()
            .await;
        self.channels.insert(id.to_string(), ch.clone());
        ch
    }
}

#[messages]
impl Supervisor {
    /// Ensure a channel with `id` exists, returning its actor ref.
    #[message]
    pub async fn create_channel(&mut self, id: String) -> ChannelRef {
        ChannelRef(self.ensure(&id).await)
    }

    /// Phoenix `Presence.track` on a named channel.
    #[message]
    pub async fn track_client(
        &mut self,
        channel: String,
        key: String,
        payload: PresencePayload,
    ) -> Tracked {
        let ch = self.ensure(&channel).await;
        ch.ask(Track { key, payload }).await.unwrap()
    }

    /// Phoenix `Presence.untrack` on a named channel.
    #[message]
    pub async fn untrack_client(&mut self, channel: String, key: String) {
        let _ = self
            .channels
            .get(&channel)
            .map(|ch| ch.tell(Untrack { key }));
    }

    /// Phoenix `Presence.list` on a named channel.
    #[message]
    pub async fn list_channel(&self, channel: String) -> PresenceList {
        match self.channels.get(&channel) {
            Some(ch) => ch.ask(List).await.unwrap(),
            None => PresenceList(Default::default()),
        }
    }

    /// Phoenix `Presence.list_diff` on a named channel.
    #[message]
    pub async fn list_diff_client(&mut self, channel: String, rev: u64) -> DiffResult {
        match self.channels.get(&channel) {
            Some(ch) => ch.ask(ListDiffSince { rev }).await.unwrap(),
            None => DiffResult {
                diff: Default::default(),
                rev: 0,
            },
        }
    }

    /// Subscribe an actor (that handles `Broadcast`) to a named channel.
    #[message]
    pub async fn subscribe_client<A: kameo::Actor + Message<Broadcast>>(
        &mut self,
        channel: String,
        sub: Subscribe<A>,
    ) {
        if let Some(ch) = self.channels.get(&channel) {
            let _ = ch.tell(sub).await;
        }
    }
}

/// `create_channel` reply: the channel ref.
#[derive(Debug, Clone, Reply)]
pub struct ChannelRef(pub ActorRef<Channel>);
