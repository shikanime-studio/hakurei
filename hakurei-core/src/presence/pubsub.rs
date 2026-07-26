//! Minimal publish-subscribe actor (adapted from `kameo_actors::pubsub`).
//!
//! `kameo` 0.22 ships no pubsub; the `kameo_actors` crate that has it is a
//! separate dependency. We only need broadcast-to-subscribers, so this is the
//! ~40-line core reimplemented here. Messages must be `Clone` (cloned per
//! subscriber). `()` is used as the reply so no extra `Reply` wiring is needed.
//!
//! ponytail: single delivery strategy (Guaranteed `tell`). No filters, no
//! timeouts — presence fan-out doesn't need topic filtering yet.

use std::collections::HashMap;

use kameo::Reply;
use kameo::actors::Recipient;
use kameo::error::Infallible;
use kameo::error::SendError;
use kameo::message::{Context, Message};

use crate::presence::PresenceDiff;

/// A presence-change broadcast delivered to every subscriber (Phoenix
/// Channels style: a lean delta + revision).
#[derive(Debug, Clone, Reply)]
pub struct Broadcast {
    pub diff: PresenceDiff,
    pub rev: u64,
}

/// Subscribe an actor to receive every `Broadcast` published here.
#[derive(Debug, Clone)]
pub struct Subscribe(pub Recipient<Broadcast>);

impl Reply for Subscribe {
    type Ok = ();
    type Error = Infallible;
    type Value = ();
    fn to_result(self) -> Result<(), Infallible> {
        Ok(())
    }
    fn into_any_err(self) -> Option<Box<dyn kameo::reply::ReplyError>> {
        None
    }
    fn into_value(self) {}
}

/// The pubsub actor: holds the subscriber set and relays `Broadcast`s to all.
#[derive(Default)]
pub struct PubSub {
    subscribers: HashMap<Recipient<Broadcast>, ()>,
}

impl kameo::Actor for PubSub {
    type Args = ();
    type Error = Infallible;

    async fn on_start(
        _: Self::Args,
        _actor_ref: kameo::actor::ActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        Ok(PubSub::default())
    }
}

impl Message<Subscribe> for PubSub {
    type Reply = ();
    async fn handle(&mut self, msg: Subscribe, _ctx: &mut Context<Self, ()>) {
        self.subscribers.insert(msg.0, ());
    }
}

impl Message<Broadcast> for PubSub {
    type Reply = ();
    async fn handle(&mut self, msg: Broadcast, _ctx: &mut Context<Self, ()>) {
        let mut dropped = Vec::new();
        for sub in self.subscribers.keys() {
            if let Err(SendError::ActorNotRunning(_)) | Err(SendError::ActorStopped) =
                sub.tell(msg.clone()).await
            {
                dropped.push(sub.clone());
            }
        }
        for sub in dropped {
            self.subscribers.remove(&sub);
        }
    }
}
