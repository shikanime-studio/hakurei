//! The `Presence` actor: a single Phoenix-Presence tracker instance (ADR-003).
//!
//! It owns one presence map plus a bounded revision history and spawns
//! supervised `Session` children on `track`. Fan-out to subscribers and the
//! liveness `Scheduler` live one layer up, in the `Channel` actor, so a
//! `Presence` instance is reusable per channel.

use std::collections::HashMap;

use kameo::Reply;
use kameo::actor::{ActorRef, Spawn, WeakActorRef};
use kameo::error::Infallible;
use kameo::message::{Context, Message};
use kameo::messages;
use kameo::prelude::ActorStopReason;
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use kameo_actors::scheduler::{Scheduler, SetInterval};

use crate::presence::{
    BroadcastDelta, Meta, PresenceDiff, PresenceMap, PresencePayload, PresenceStatus,
    channel::Channel, new_presence_ref,
};

/// Per-client session limits, owned by the session (passed in at spawn time).
#[derive(Debug, Clone, Copy)]
pub struct SessionLimits {
    pub idle: std::time::Duration,
    pub timeout: std::time::Duration,
}

impl Default for SessionLimits {
    fn default() -> Self {
        Self {
            idle: std::time::Duration::from_secs(30),
            timeout: std::time::Duration::from_secs(120),
        }
    }
}

/// One `Scheduler` per async task, driving the liveness `Probe` intervals of
/// every session across all channels in that task.
thread_local! {
    static SCHEDULER: std::cell::OnceCell<ActorRef<Scheduler>> = const { std::cell::OnceCell::new() };
}

fn scheduler() -> Option<ActorRef<Scheduler>> {
    SCHEDULER.with(|c| {
        c.get().cloned().or_else(|| {
            let s = Scheduler::spawn(Scheduler::new());
            let _ = c.set(s.clone());
            Some(s)
        })
    })
}

/// Authoritative Phoenix-Presence tracker for one channel.
#[derive(Debug, Default)]
pub struct Presence {
    /// This instance's own ref, so sessions can route lifecycle messages back.
    self_ref: Option<ActorRef<Presence>>,
    /// The owning `Channel` actor, so committed deltas can be broadcast.
    channel: Option<ActorRef<Channel>>,
    presence: HashMap<String, PresenceMap>,
    children: HashMap<String, ActorRef<Session>>,
    /// Bounded history of presence snapshots per revision, for `list_diff_since`.
    history: Vec<(u64, HashMap<String, PresenceMap>)>,
    rev: u64,
}

impl Presence {
    fn owner_ref(&self) -> ActorRef<Presence> {
        self.self_ref
            .clone()
            .expect("Presence self ref not set; spawn with Args = (Channel ref,)")
    }

    /// Push a change: bump the revision, record a bounded snapshot, and relay the
    /// lean `(diff, rev)` delta to the owning `Channel` for broadcast.
    async fn commit(&mut self) {
        self.rev = self.rev.wrapping_add(1);
        self.history.push((self.rev, self.presence.clone()));
        let cap = 64;
        if self.history.len() > cap {
            self.history.drain(..self.history.len() - cap);
        }
        let prev = self
            .history
            .iter()
            .rev()
            .nth(1)
            .map(|(_, snap)| snap.clone())
            .unwrap_or_default();
        let diff = PresenceMap::diff(&self.presence, &prev);
        if let Some(channel) = &self.channel {
            let _ = channel
                .tell(BroadcastDelta {
                    diff,
                    rev: self.rev,
                })
                .await;
        }
    }
}

#[messages]
impl Presence {
    /// Phoenix `Presence.track(topic, key, meta)`: join (or replace) a client.
    /// Returns the spawned/kept `Session` ref so the caller can send keepalives.
    #[message]
    pub async fn track(&mut self, key: String, payload: PresencePayload) -> Tracked {
        if let Some(child) = self.children.get(&key) {
            // Replace the existing payload (Phoenix `track` replaces metas).
            let _ = child.tell(ReplaceMeta { payload }).await;
            return Tracked(child.clone());
        }
        let owner = self.owner_ref();
        let meta = Meta {
            presence_ref: new_presence_ref(),
            payload: PresencePayload {
                tick: self.rev,
                status: PresenceStatus::Online,
                data: payload.data,
            },
        };
        let child = Session::supervise(
            &owner,
            SessionArgs {
                owner: owner.clone(),
                key: key.clone(),
                limits: SessionLimits::default(),
                meta,
            },
        )
        .restart_policy(RestartPolicy::Transient)
        .restart_limit(5, std::time::Duration::from_secs(5))
        .spawn()
        .await;
        self.children.insert(key.clone(), child.clone());
        // Drive Idle/Logout detection via the shared scheduler (first tick now, then every `idle`).
        if let Some(scheduler) = scheduler() {
            let _ = scheduler
                .tell(SetInterval::new(
                    child.downgrade(),
                    SessionLimits::default().idle,
                    Probe,
                ))
                .await;
        }
        Tracked(child)
    }

    /// Phoenix `Presence.untrack(topic, key)`: gracefully drop a client.
    #[message]
    pub async fn untrack(&mut self, key: String) {
        if let Some(child) = self.children.get(&key) {
            let _ = child.tell(SessionLeave).await;
        }
    }

    /// Phoenix `Presence.list(topic)`: the full presence map.
    #[message]
    pub fn list(&self) -> PresenceList {
        PresenceList(self.presence.clone())
    }

    /// Phoenix `Presence.list_diff(rev)`: joins/leaves since `rev`.
    #[message]
    pub fn list_diff_since(&mut self, rev: u64) -> DiffResult {
        let prev = self
            .history
            .iter()
            .find(|(r, _)| *r == rev)
            .map(|(_, snap)| snap.clone())
            .unwrap_or_default();
        let diff = PresenceMap::diff(&self.presence, &prev);
        DiffResult {
            diff,
            rev: self.rev,
        }
    }
}

/// Wrapper so `track` can return an `ActorRef` (kameo `Reply` isn't impl'd for it).
#[derive(Debug, Clone, Reply)]
pub struct Tracked(pub ActorRef<Session>);

/// Wrapper so `list` can return a `HashMap` (kameo `Reply` isn't impl'd for it).
#[derive(Debug, Clone, Reply)]
pub struct PresenceList(pub HashMap<String, PresenceMap>);

/// Wrapper for `list_diff_since`'s tuple reply.
#[derive(Debug, Clone, Reply)]
pub struct DiffResult {
    pub diff: PresenceDiff,
    pub rev: u64,
}

/// Boundary message: subscribe an actor to presence broadcasts. `Channel`
/// forwards this into its internal `kameo_actors::pubsub`.
pub struct Subscribe<A: kameo::Actor>(pub kameo::actor::ActorRef<A>);

impl kameo::Actor for Presence {
    type Args = ActorRef<Channel>;
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::OneForOne
    }

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        Ok(Presence {
            self_ref: Some(actor_ref),
            channel: Some(args),
            presence: HashMap::new(),
            children: HashMap::new(),
            history: Vec::new(),
            rev: 0,
        })
    }
}

// --- Session child -------------------------------------------------------

/// Args for spawning a `Session` child (cloned for restarts).
#[derive(Debug, Clone)]
pub struct SessionArgs {
    /// The owning `Presence` instance this session belongs to.
    pub owner: ActorRef<Presence>,
    pub key: String,
    pub limits: SessionLimits,
    pub meta: Meta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reply)]
pub enum SessionStatus {
    Active,
    Idle,
    LoggedOut,
}

/// Per-client session child. `keepalive` records liveness; `probe` derives
/// `Active`/`Idle`/`LoggedOut` and `ctx.stop()`s on logout. On (re-)start it
/// tells the `Presence` to (re-)join; on graceful stop it tells the `Presence`
/// to leave. A panic is restarted by the `Presence` (Transient) and re-joins.
#[derive(Debug)]
pub struct Session {
    owner: ActorRef<Presence>,
    key: String,
    limits: SessionLimits,
    payload: PresencePayload,
    last_seen: Option<std::time::Instant>,
    logged_out: bool,
}

impl kameo::Actor for Session {
    type Args = SessionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, _: ActorRef<Self>) -> Result<Self, Self::Error> {
        let payload = args.meta.payload.clone();
        let me = Session {
            owner: args.owner.clone(),
            key: args.key,
            limits: args.limits,
            payload,
            last_seen: None,
            logged_out: false,
        };
        // Re-join (also fires on panic-restart): keep the same key + presence_ref.
        let _ = me
            .owner
            .tell(PresenceJoin {
                key: me.key.clone(),
                meta: Meta {
                    presence_ref: args.meta.presence_ref,
                    payload: me.payload.clone(),
                },
            })
            .await;
        Ok(me)
    }

    async fn on_stop(
        &mut self,
        _: WeakActorRef<Self>,
        reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        // Graceful exit (leave / logout) drops the presence; a panic is skipped
        // so the supervisor can restart and re-join.
        if matches!(reason, ActorStopReason::Normal) {
            let _ = self
                .owner
                .tell(PresenceLeave {
                    key: self.key.clone(),
                })
                .await;
        }
        Ok(())
    }
}

#[messages]
impl Session {
    #[message]
    pub async fn keepalive(&mut self) -> SessionStatus {
        if self.logged_out {
            return SessionStatus::LoggedOut;
        }
        self.last_seen = Some(std::time::Instant::now());
        let _ = self
            .owner
            .tell(PresenceSetStatus {
                key: self.key.clone(),
                status: PresenceStatus::Online,
            })
            .await;
        SessionStatus::Active
    }
}

/// Periodically-scheduled liveness probe (driven by the `Channel`'s `Scheduler`).
/// Defined manually (not via `#[message]`) so it derives `Clone` for
/// `kameo_actors::scheduler::SetInterval`.
#[derive(Debug, Clone)]
pub struct Probe;

impl Reply for Probe {
    type Ok = SessionStatus;
    type Error = Infallible;
    type Value = SessionStatus;
    fn to_result(self) -> Result<SessionStatus, Infallible> {
        Ok(SessionStatus::Active)
    }
    fn into_any_err(self) -> Option<Box<dyn kameo::reply::ReplyError>> {
        None
    }
    fn into_value(self) -> SessionStatus {
        SessionStatus::Active
    }
}

impl Message<Probe> for Session {
    type Reply = SessionStatus;
    async fn handle(
        &mut self,
        _msg: Probe,
        ctx: &mut Context<Self, SessionStatus>,
    ) -> SessionStatus {
        if self.logged_out {
            return SessionStatus::LoggedOut;
        }
        let Some(last_seen) = self.last_seen else {
            self.logged_out = true;
            let _ = self
                .owner
                .tell(PresenceLeave {
                    key: self.key.clone(),
                })
                .await;
            ctx.stop();
            return SessionStatus::LoggedOut;
        };
        let elapsed = last_seen.elapsed();
        if elapsed >= self.limits.timeout {
            self.logged_out = true;
            let _ = self
                .owner
                .tell(PresenceLeave {
                    key: self.key.clone(),
                })
                .await;
            ctx.stop();
            SessionStatus::LoggedOut
        } else if elapsed >= self.limits.idle {
            let _ = self
                .owner
                .tell(PresenceSetStatus {
                    key: self.key.clone(),
                    status: PresenceStatus::Idle,
                })
                .await;
            SessionStatus::Idle
        } else {
            SessionStatus::Active
        }
    }
}

// --- Cross-actor message structs (shared types; manual `impl Message`) ---

/// Presence -> Session: update the client's opaque payload.
#[derive(Debug, Clone)]
pub struct ReplaceMeta {
    pub payload: PresencePayload,
}
impl Reply for ReplaceMeta {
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
impl Message<ReplaceMeta> for Session {
    type Reply = ();
    async fn handle(&mut self, msg: ReplaceMeta, _ctx: &mut Context<Self, ()>) {
        self.payload = msg.payload.clone();
        let _ = self
            .owner
            .tell(PresenceReplacePayload {
                key: self.key.clone(),
                payload: self.payload.clone(),
            })
            .await;
    }
}

/// Presence -> Session: graceful stop.
#[derive(Debug, Clone)]
pub struct SessionLeave;
impl Reply for SessionLeave {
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
impl Message<SessionLeave> for Session {
    type Reply = ();
    async fn handle(&mut self, _msg: SessionLeave, ctx: &mut Context<Self, ()>) {
        ctx.stop();
    }
}

/// Session -> Presence: (re-)join.
#[derive(Debug, Clone)]
pub struct PresenceJoin {
    pub key: String,
    pub meta: Meta,
}
impl Reply for PresenceJoin {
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
impl Message<PresenceJoin> for Presence {
    type Reply = ();
    async fn handle(&mut self, msg: PresenceJoin, _ctx: &mut Context<Self, ()>) {
        self.presence
            .entry(msg.key)
            .or_default()
            .metas
            .insert(msg.meta.presence_ref.clone(), msg.meta);
        self.commit().await;
    }
}

/// Session -> Presence: graceful leave.
#[derive(Debug, Clone)]
pub struct PresenceLeave {
    pub key: String,
}
impl Reply for PresenceLeave {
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
impl Message<PresenceLeave> for Presence {
    type Reply = ();
    async fn handle(&mut self, msg: PresenceLeave, _ctx: &mut Context<Self, ()>) {
        if self.presence.remove(&msg.key).is_some() {
            self.children.remove(&msg.key);
            self.commit().await;
        }
    }
}

/// Session -> Presence: liveness status flip.
#[derive(Debug, Clone)]
pub struct PresenceSetStatus {
    pub key: String,
    pub status: PresenceStatus,
}
impl Reply for PresenceSetStatus {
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
impl Message<PresenceSetStatus> for Presence {
    type Reply = ();
    async fn handle(&mut self, msg: PresenceSetStatus, _ctx: &mut Context<Self, ()>) {
        if let Some(p) = self.presence.get_mut(&msg.key) {
            for m in p.metas.values_mut() {
                m.payload.status = msg.status;
            }
            self.commit().await;
        }
    }
}

/// Session -> Presence: payload changed.
#[derive(Debug, Clone)]
pub struct PresenceReplacePayload {
    pub key: String,
    pub payload: PresencePayload,
}
impl Reply for PresenceReplacePayload {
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
impl Message<PresenceReplacePayload> for Presence {
    type Reply = ();
    async fn handle(&mut self, msg: PresenceReplacePayload, _ctx: &mut Context<Self, ()>) {
        if let Some(p) = self.presence.get_mut(&msg.key) {
            let payload = msg.payload;
            for m in p.metas.values_mut() {
                m.payload = payload.clone();
            }
            self.commit().await;
        }
    }
}
