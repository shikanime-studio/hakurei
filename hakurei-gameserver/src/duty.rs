//! Work that a server never stops doing, such as renewing its lease.
//!
//! Each piece is an actor under a supervisor (ADR-0017). A bug that ends it once
//! would otherwise go unnoticed until the server is of no use anymore.

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use kameo::actor::{ActorId, ActorRef, Spawn as _, WeakActorRef};
use kameo::error::{ActorStopReason, Infallible};
use kameo::mailbox::{MailboxReceiver, Signal};
use kameo::supervision::RestartPolicy;
use std::ops::ControlFlow;

/// Pause before the work starts again after it panicked.
const PAUSE: Duration = Duration::from_secs(1);

type Work = Arc<dyn Fn() -> BoxFuture<'static, ()> + Send + Sync>;

/// Dropping it stops the work.
pub(crate) struct Duty {
    _supervisor: ActorRef<Supervisor>,
}

impl Duty {
    /// Do `work`, and start it again whenever it panics. When it returns, it is
    /// done. Must run inside a Tokio runtime.
    pub fn new<F>(name: &'static str, work: impl Fn() -> F + Send + Sync + 'static) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let work: Work = Arc::new(move || Box::pin(work()));
        Self {
            _supervisor: Supervisor::spawn((name, work)),
        }
    }
}

struct Supervisor;

impl kameo::Actor for Supervisor {
    type Args = (&'static str, Work);
    type Error = Infallible;

    async fn on_start((name, work): Self::Args, me: ActorRef<Self>) -> Result<Self, Infallible> {
        let runs = std::sync::atomic::AtomicU32::new(0);
        Worker::supervise_with(&me, move || {
            let runs = runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if runs > 0 {
                tracing::error!(name, runs, "starting again after a panic");
            }
            (work.clone(), runs > 0)
        })
        .restart_policy(RestartPolicy::Transient)
        // There is nobody else who could do it.
        .restart_limit(u32::MAX, PAUSE)
        .spawn()
        .await;
        Ok(Self)
    }

    async fn on_link_died(
        &mut self,
        _: WeakActorRef<Self>,
        _: ActorId,
        _: ActorStopReason,
    ) -> Result<ControlFlow<ActorStopReason>, Infallible> {
        Ok(ControlFlow::Break(ActorStopReason::Normal))
    }
}

struct Worker(BoxFuture<'static, ()>);

impl kameo::Actor for Worker {
    type Args = (Work, bool);
    type Error = Infallible;

    async fn on_start((work, again): Self::Args, _: ActorRef<Self>) -> Result<Self, Infallible> {
        Ok(Self(Box::pin(async move {
            if again {
                tokio::time::sleep(PAUSE).await;
            }
            work().await;
        })))
    }

    /// Work until the supervisor wants something.
    async fn next(
        &mut self,
        _: WeakActorRef<Self>,
        mailbox: &mut MailboxReceiver<Self>,
    ) -> Result<Option<Signal<Self>>, Infallible> {
        tokio::select! {
            biased;
            signal = mailbox.recv() => Ok(signal),
            () = &mut self.0 => Ok(Some(Signal::Stop)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn work_goes_on_after_a_panic_and_stops_with_its_owner() {
        let rounds = Arc::new(AtomicU32::new(0));
        let count = rounds.clone();
        let duty = Duty::new("test", move || {
            let count = count.clone();
            async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    if count.fetch_add(1, Ordering::Relaxed) % 5 == 4 {
                        panic!("a bug");
                    }
                }
            }
        });
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert!(rounds.load(Ordering::Relaxed) > 100);

        drop(duty);
        tokio::time::sleep(Duration::from_secs(1)).await;
        let stopped_at = rounds.load(Ordering::Relaxed);
        tokio::time::sleep(Duration::from_secs(10)).await;
        assert_eq!(rounds.load(Ordering::Relaxed), stopped_at);
    }
}
