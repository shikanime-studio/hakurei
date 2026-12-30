//! Which server owns which room (ADR-0011).
//!
//! Every server renews a row in the `node` table and reads the others'. From
//! that list each one computes the same owner for a room id, so there is no
//! coordinator, and a server that joins takes over its share by itself. Lists
//! can differ for a moment. That is safe, because loading a room locks its
//! previous owner out (see `store`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sqlx::PgPool;
use tokio::sync::watch;
use tonic::transport::{Channel, Endpoint};
use tonic::{Code, Request, Response, Status};

use crate::duty::Duty;
use crate::pg::pool_options;
use crate::status::Status as ServerStatus;

/// How often a server renews its row and reads the others.
pub const BEAT: Duration = Duration::from_secs(1);
/// A server that has not renewed its row for this long has lost its rooms.
const LEASE: Duration = Duration::from_secs(5);
/// Longest wait for a peer's answer. A frozen peer still accepts connections.
pub const PEER_TIMEOUT: Duration = Duration::from_secs(5);

/// Marks a request that another server passed on. It is answered where it
/// lands, so two servers with different lists cannot pass it back and forth.
pub const FORWARDED: &str = "x-hakurei-forwarded";
/// What a forwarded request keeps. The owner checks the token itself, so
/// servers do not have to trust each other about who the player is.
const KEPT_HEADERS: [&str; 2] = ["authorization", "x-hakurei-subject"];

#[derive(Clone)]
pub struct Cluster {
    /// `None` for a server on its own, which owns every room.
    node: Option<Arc<Node>>,
    stopping: Arc<watch::Sender<bool>>,
    /// Counts the rooms in memory, once for each kind of room.
    counts: Arc<Mutex<Vec<Count>>>,
}

type Count = Box<dyn Fn() -> usize + Send>;

struct Node {
    url: String,
    /// One connection of its own, so that busy rooms cannot delay a beat.
    db: PgPool,
    live: watch::Sender<Live>,
    leaving: AtomicBool,
    peers: Mutex<HashMap<String, Channel>>,
    /// Renews the lease, from joining on.
    beating: Mutex<Option<Duty>>,
}

/// The servers that were running at the last beat.
#[derive(Clone)]
struct Live {
    urls: Vec<String>,
    until: Instant,
}

impl Cluster {
    /// A server that shares its rooms with nobody.
    pub fn alone() -> Self {
        Self {
            node: None,
            stopping: Arc::new(watch::Sender::new(false)),
            counts: Arc::default(),
        }
    }

    /// A server that others reach at `url`. It owns nothing until it joins.
    pub fn new(pool: &PgPool, url: &str) -> Result<Self, String> {
        // Forwarded requests carry bearer tokens, so say what is missing
        // instead of failing at the first forward.
        if !url.starts_with("http://") {
            return Err(format!(
                "node URL {url:?} must start with http://; TLS between servers is not supported"
            ));
        }
        Endpoint::from_shared(url.to_string()).map_err(|e| format!("node URL {url:?}: {e}"))?;
        let db = pool_options()
            .max_connections(1)
            .connect_lazy_with((*pool.connect_options()).clone());
        let live = Live {
            urls: Vec::new(),
            until: Instant::now(),
        };
        let mut cluster = Self::alone();
        cluster.node = Some(Arc::new(Node {
            url: url.to_string(),
            db,
            live: watch::Sender::new(live),
            leaving: AtomicBool::new(false),
            peers: Mutex::default(),
            beating: Mutex::default(),
        }));
        Ok(cluster)
    }

    /// Start owning rooms. Call it once the server accepts connections.
    pub async fn join(&self) -> Result<(), String> {
        let Some(node) = &self.node else {
            return Ok(());
        };
        node.beat().await.map_err(|e| format!("join: {e}"))?;
        let weak = Arc::downgrade(node);
        let beating = Duty::new("renew the lease", move || {
            let node = weak.clone();
            async move {
                loop {
                    tokio::time::sleep(BEAT).await;
                    let Some(node) = node.upgrade() else { break };
                    if let Err(e) = node.beat().await {
                        tracing::warn!(error = %e, "could not renew this server's lease");
                        // Wakes those who have to notice that the lease ran out.
                        node.live.send_modify(|_| {});
                    }
                }
            }
        });
        *node.beating.lock().unwrap() = Some(beating);
        Ok(())
    }

    /// Hand every room to the other servers. Returns once they know.
    pub async fn leave(&self) {
        if let Some(node) = &self.node {
            node.leaving.store(true, Ordering::SeqCst);
            match node.beat().await {
                Ok(()) if node.live.borrow().urls.is_empty() => {}
                Ok(()) => tokio::time::sleep(2 * BEAT).await,
                Err(e) => tracing::warn!(error = %e, "left without telling the others"),
            }
        }
        self.stopping.send_replace(true);
    }

    /// Resolves when this server is about to exit.
    pub fn stopped(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut stopping = self.stopping.subscribe();
        async move {
            let _ = stopping.wait_for(|stopping| *stopping).await;
        }
    }

    /// Whether players should connect to this server: it has a lease, and is not
    /// about to stop.
    pub fn is_ready(&self) -> bool {
        let leased = |node: &Arc<Node>| {
            !node.leaving.load(Ordering::SeqCst) && node.live.borrow().until > Instant::now()
        };
        !*self.stopping.borrow() && self.node.as_ref().is_none_or(leased)
    }

    /// Add what `count` returns to the rooms in this server's status.
    pub(crate) fn count_rooms(&self, count: impl Fn() -> usize + Send + 'static) {
        self.counts.lock().unwrap().push(Box::new(count));
    }

    /// How busy this server is, and who else it sees.
    pub fn status(&self) -> ServerStatus {
        let rooms: usize = self.counts.lock().unwrap().iter().map(|c| c()).sum();
        let servers = self.node.as_ref().map(|node| {
            let live = node.live.borrow();
            // Without a lease, what it saw last no longer counts.
            let leased = live.until > Instant::now();
            leased.then(|| live.urls.clone()).unwrap_or_default()
        });
        ServerStatus {
            rooms: rooms as u64,
            clustered: servers.is_some(),
            servers: servers.unwrap_or_default(),
        }
    }

    /// Whether this server owns the room.
    pub fn is_mine(&self, room: u64) -> bool {
        matches!(self.owner(room), Ok(None))
    }

    /// The server to pass a request about `room` on to, or `None` to answer
    /// it here.
    pub fn peer_for<T>(&self, room: u64, request: &Request<T>) -> Result<Option<Peer>, Status> {
        let owner = self.owner(room)?;
        if request.metadata().contains_key(FORWARDED) {
            return Ok(None);
        }
        Ok(owner)
    }

    /// The other server that owns `room`, or `None` if this one does.
    pub fn owner(&self, room: u64) -> Result<Option<Peer>, Status> {
        let Some(node) = &self.node else {
            return Ok(None);
        };
        let live = node.live.borrow();
        if live.until < Instant::now() {
            return Err(Status::unavailable("this server lost its database lease"));
        }
        match owner_of(room, &live.urls) {
            Some(url) if url != node.url => Ok(Some(node.peer(url))),
            // Nobody else is left: serve until the process ends.
            _ => Ok(None),
        }
    }

    /// Resolves after every beat, successful or not. A server alone
    /// keeps the same time.
    pub async fn next_beat(&self) {
        match &self.node {
            Some(node) => {
                let _ = node.live.subscribe().changed().await;
            }
            None => tokio::time::sleep(BEAT).await,
        }
    }
}

impl Node {
    /// Renew the lease, or drop it when leaving, and read who else is live.
    async fn beat(&self) -> Result<(), String> {
        let sent = Instant::now();
        let lease = LEASE.as_secs_f64();
        let work = async {
            if self.leaving.load(Ordering::SeqCst) {
                sqlx::query("DELETE FROM node WHERE url = $1")
                    .bind(&self.url)
                    .execute(&self.db)
                    .await?;
            } else {
                sqlx::query(
                    "INSERT INTO node (url, expires) \
                     VALUES ($1, now() + make_interval(secs => $2)) \
                     ON CONFLICT (url) DO UPDATE SET expires = EXCLUDED.expires",
                )
                .bind(&self.url)
                .bind(lease)
                .execute(&self.db)
                .await?;
            }
            sqlx::query("DELETE FROM node WHERE expires < now() - interval '1 hour'")
                .execute(&self.db)
                .await?;
            sqlx::query_scalar("SELECT url FROM node WHERE expires > now() ORDER BY url")
                .fetch_all(&self.db)
                .await
        };
        let urls: Vec<String> = tokio::time::timeout(LEASE / 2, work)
            .await
            .map_err(|_| "the database did not answer in time".to_string())?
            .map_err(|e: sqlx::Error| e.to_string())?;
        if self.live.borrow().urls != urls {
            tracing::info!(?urls, "live servers changed");
            self.peers
                .lock()
                .unwrap()
                .retain(|url, _| urls.contains(url));
        }
        self.live.send_replace(Live {
            urls,
            until: sent + LEASE,
        });
        Ok(())
    }

    fn peer(&self, url: &str) -> Peer {
        let mut peers = self.peers.lock().unwrap();
        let channel = peers.entry(url.to_string()).or_insert_with(|| {
            Endpoint::from_shared(url.to_string())
                .expect("every server checks its URL before it joins")
                .connect_timeout(Duration::from_secs(1))
                // Notices a dead peer under an open Subscribe stream.
                .http2_keep_alive_interval(Duration::from_secs(2))
                .keep_alive_timeout(Duration::from_secs(3))
                .connect_lazy()
        });
        Peer {
            channel: channel.clone(),
        }
    }
}

/// Rendezvous hashing: the server with the highest score for this room. A
/// server that joins or leaves moves only its own share.
pub fn owner_of(room: u64, urls: &[String]) -> Option<&str> {
    urls.iter()
        .max_by_key(|url| score(room, url))
        .map(String::as_str)
}

/// Every server must compute the same score, also while two versions run side
/// by side, so this cannot use the standard library's unspecified hasher.
fn score(room: u64, url: &str) -> u64 {
    // FNV-1a over the URL, then the SplitMix64 finalizer over both.
    let url = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let mut x = room ^ url;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Another server.
#[derive(Clone)]
pub struct Peer {
    channel: Channel,
}

impl Peer {
    /// The connection to it, for the client of any gRPC service.
    pub fn channel(&self) -> Channel {
        self.channel.clone()
    }
}

/// The player's request, ready to be passed on.
pub fn forward<T>(request: Request<T>) -> Request<T> {
    let (metadata, _, message) = request.into_parts();
    let mut forwarded = forward_stream(&metadata, message);
    forwarded.set_timeout(PEER_TIMEOUT);
    forwarded
}

/// Like [`forward`], for a call whose answer never ends.
pub fn forward_stream<T>(metadata: &tonic::metadata::MetadataMap, message: T) -> Request<T> {
    let mut request = Request::new(message);
    for name in KEPT_HEADERS {
        if let Some(value) = metadata.get(name) {
            request.metadata_mut().insert(name, value.clone());
        }
    }
    request
        .metadata_mut()
        .insert(FORWARDED, "1".parse().expect("valid header"));
    crate::calls::continue_trace(request.metadata_mut());
    request
}

/// The peer's answer as our own. A lost peer becomes `UNAVAILABLE`.
pub fn answer<T>(result: Result<Response<T>, Status>) -> Result<Response<T>, Status> {
    match result {
        Ok(response) => Ok(Response::new(response.into_inner())),
        Err(e) => Err(match e.code() {
            Code::Unknown | Code::Cancelled | Code::DeadlineExceeded => {
                Status::unavailable(format!("the room's server did not answer: {}", e.message()))
            }
            _ => Status::new(e.code(), e.message()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("http://10.0.0.{i}:50051")).collect()
    }

    fn shares(urls: &[String]) -> HashMap<&str, usize> {
        let mut shares = HashMap::new();
        for room in 0..10_000 {
            *shares.entry(owner_of(room, urls).unwrap()).or_default() += 1;
        }
        shares
    }

    #[test]
    fn every_server_gets_a_fair_share() {
        for n in 1..=8 {
            let urls = urls(n);
            let shares = shares(&urls);
            assert_eq!(shares.len(), n);
            for (url, share) in shares {
                let fair = 10_000 / n;
                assert!(
                    share.abs_diff(fair) < fair / 5,
                    "{url} has {share} of a fair {fair}"
                );
            }
        }
    }

    #[test]
    fn joining_server_takes_rooms_from_the_others_and_moves_no_other() {
        let (three, four) = (urls(3), urls(4));
        for room in 0..10_000 {
            let (before, after) = (owner_of(room, &three), owner_of(room, &four));
            assert!(after == before || after == Some(&four[3]));
        }
    }

    /// Changing the hash would split rooms between old and new servers
    /// during an update.
    #[test]
    fn scores_never_change() {
        assert_eq!(score(1, "http://a:1"), 0x01b7_db9a_1f4a_4bf0);
    }

    #[test]
    fn forwarded_request_keeps_only_the_identity() {
        let mut request = Request::new(());
        for (name, value) in [("authorization", "Bearer t"), ("x-other", "1")] {
            request.metadata_mut().insert(name, value.parse().unwrap());
        }
        let forwarded = forward(request);
        assert_eq!(
            forwarded.metadata().get("authorization").unwrap(),
            "Bearer t"
        );
        assert!(forwarded.metadata().get("x-other").is_none());
        assert!(
            Cluster::alone().peer_for(1, &forwarded).unwrap().is_none(),
            "a forwarded request stays where it lands"
        );
    }
}
