//! Actor-seam tests for the Presence / Channel / Supervisor actor tree (ADR-003).

use hakurei_core::presence::channel::Channel;
use hakurei_core::presence::supervisor::{CreateChannel, Supervisor};
use hakurei_core::presence::{
    Broadcast, List, ListDiffSince, PresencePayload, PresenceStatus, Snapshot, Subscribe, Track,
    Tracked, Untrack, spawn_supervisor,
};
use kameo::Actor;
use kameo::Reply;
use kameo::actor::{ActorRef, Spawn};
use kameo::message::{Context, Message};
use std::sync::{Arc, Mutex};

/// A recorder that captures every `Broadcast` it receives, so we can assert
/// the pubsub fan-out actually delivers.
#[derive(Default)]
struct Recorder {
    received: Arc<Mutex<Vec<Broadcast>>>,
}

impl Actor for Recorder {
    type Args = Arc<Mutex<Vec<Broadcast>>>;
    type Error = kameo::error::Infallible;

    async fn on_start(args: Self::Args, _: ActorRef<Self>) -> Result<Self, Self::Error> {
        Ok(Recorder { received: args })
    }
}

impl Message<Broadcast> for Recorder {
    type Reply = ();
    async fn handle(&mut self, msg: Broadcast, _ctx: &mut Context<Self, ()>) {
        self.received.lock().unwrap().push(msg);
    }
}

fn recorder() -> (ActorRef<Recorder>, Arc<Mutex<Vec<Broadcast>>>) {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let rec = Recorder::spawn(buf.clone());
    (rec, buf)
}

/// Stand up a supervisor + one channel and return both.
async fn tree(channel_id: &str) -> (ActorRef<Supervisor>, ActorRef<Channel>) {
    let sup = spawn_supervisor();
    let ch = sup
        .ask(CreateChannel {
            id: channel_id.to_string(),
        })
        .await
        .expect("create_channel")
        .0;
    (sup, ch)
}

#[tokio::test]
async fn create_channel_then_track_shows_presence() {
    let (_sup, ch) = tree("alpha").await;
    ch.ask(Track {
        key: "alice".into(),
        payload: PresencePayload::from("{\"zone\":\"a\"}".to_string()),
    })
    .await
    .unwrap();

    let list = ch.ask(List).await.unwrap();
    let presence = list.0.get("alice").expect("alice present");
    assert_eq!(presence.metas.len(), 1);
    let meta = presence.metas.values().next().unwrap();
    assert_eq!(meta.payload.status, PresenceStatus::Online);
    assert_eq!(meta.payload.as_data(), "{\"zone\":\"a\"}");
}

#[tokio::test]
async fn untrack_removes_presence() {
    let (_sup, ch) = tree("bravo").await;
    ch.ask(Track {
        key: "bob".into(),
        payload: PresencePayload::from("{}".to_string()),
    })
    .await
    .unwrap();
    ch.ask(Untrack { key: "bob".into() }).await.unwrap();

    let list = ch.ask(List).await.unwrap();
    assert!(list.0.get("bob").is_none());
}

#[tokio::test]
async fn list_diff_since_returns_only_changes() {
    let (_sup, ch) = tree("charlie").await;
    ch.ask(Track {
        key: "cara".into(),
        payload: PresencePayload::from("{}".to_string()),
    })
    .await
    .unwrap();
    let d1 = ch.ask(ListDiffSince { rev: 0 }).await.unwrap();
    assert!(!d1.diff.joins.is_empty());

    ch.ask(Untrack { key: "cara".into() }).await.unwrap();
    let d2 = ch.ask(ListDiffSince { rev: d1.rev }).await.unwrap();
    assert!(!d2.diff.leaves.is_empty());
    assert!(d2.rev > d1.rev);
}

#[tokio::test]
async fn supervisor_routes_to_named_channel() {
    let (sup, _a) = tree("delta").await;
    // Track through the supervisor; it fans out to the "delta" channel.
    let tracked: Tracked = sup
        .ask(hakurei_core::presence::supervisor::TrackClient {
            channel: "delta".into(),
            key: "eve".into(),
            payload: PresencePayload::from("{}".to_string()),
        })
        .await
        .unwrap();
    assert!(tracked.0.is_alive());

    let ch = sup
        .ask(CreateChannel { id: "delta".into() })
        .await
        .unwrap()
        .0;
    let list = ch.ask(List).await.unwrap();
    assert!(list.0.contains_key("eve"));
}

#[tokio::test]
async fn pubsub_broadcasts_presence_changes() {
    let (_sup, ch) = tree("echo").await;
    let (rec, buf) = recorder();
    ch.ask(Subscribe { 0: rec }).await.unwrap();

    ch.ask(Track {
        key: "dan".into(),
        payload: PresencePayload::from("{}".to_string()),
    })
    .await
    .unwrap();

    // Give the broadcast a moment to flow through the PubSub actor.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let events = buf.lock().unwrap();
    assert!(!events.is_empty(), "subscriber received a broadcast");
    assert!(
        events.iter().any(|e| !e.diff.joins.is_empty()),
        "a broadcast carried the join delta"
    );
    // The channel revision advanced.
    assert!(ch.ask(Snapshot).await.unwrap() >= 1);
}

#[tokio::test]
async fn channel_snapshot_reflects_revision() {
    let (_sup, ch) = tree("foxtrot").await;
    assert_eq!(ch.ask(Snapshot).await.unwrap(), 0);
    ch.ask(Track {
        key: "grace".into(),
        payload: PresencePayload::from("{}".to_string()),
    })
    .await
    .unwrap();
    assert!(ch.ask(Snapshot).await.unwrap() >= 1);
}
