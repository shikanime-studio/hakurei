//! Streams that go on when a room moves to another server (ADR-0011).

use std::pin::Pin;
use std::time::Duration;

use futures::Stream;
use tokio::sync::mpsc;
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Code, Status};

use crate::cluster::Cluster;

/// What a client that watches something receives.
pub type Updates<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

/// How long a stream looks for the new owner of its room before it gives up.
/// Longer than it takes to notice that a server died.
const FOLLOW_FOR: Duration = Duration::from_secs(15);
const FOLLOW_RETRY: Duration = Duration::from_millis(200);

/// Watch a room for a client, wherever the room is. `watch` opens the updates
/// from whichever server owns the room at that moment. When they end, because
/// the room moved or its server died, it is called again.
pub async fn follow<T, W, F>(cluster: &Cluster, watch: W) -> Result<Updates<T>, Status>
where
    T: Send + 'static,
    W: Fn() -> F + Send + Sync + 'static,
    F: Future<Output = Result<Updates<T>, Status>> + Send,
{
    let first = watch().await?;
    let (tx, rx) = mpsc::channel(1);
    // Holding the cluster keeps the stream open until the server really stops.
    let cluster = cluster.clone();
    tokio::spawn(async move { pass_on(first, watch, cluster.stopped(), tx).await });
    Ok(Box::pin(ReceiverStream::new(rx)))
}

async fn pass_on<T, W, F>(
    mut updates: Updates<T>,
    watch: W,
    stopped: impl Future<Output = ()>,
    client: mpsc::Sender<Result<T, Status>>,
) where
    W: Fn() -> F,
    F: Future<Output = Result<Updates<T>, Status>>,
{
    let mut stopped = std::pin::pin!(stopped);
    loop {
        loop {
            let next = tokio::select! {
                next = updates.next() => next,
                () = client.closed() => return,
                () = &mut stopped => {
                    let e = Status::unavailable("this server is stopping, connect again");
                    let _ = client.send(Err(e)).await;
                    return;
                }
            };
            let Some(Ok(update)) = next else { break };
            if client.send(Ok(update)).await.is_err() {
                return;
            }
        }
        let give_up = tokio::time::Instant::now() + FOLLOW_FOR;
        updates = loop {
            match watch().await {
                Ok(updates) => break updates,
                Err(e)
                    if e.code() != Code::Unavailable || tokio::time::Instant::now() > give_up =>
                {
                    let _ = client.send(Err(e)).await;
                    return;
                }
                Err(_) if client.is_closed() => return,
                Err(_) => tokio::time::sleep(FOLLOW_RETRY).await,
            }
        };
    }
}
