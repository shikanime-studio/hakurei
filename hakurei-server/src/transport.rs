//! #211: transport security — TLS server credentials, the transport guard
//! (concurrency cap + per-RPC rate shedding), and explicit message-size
//! bounds.
//!
//! Everything here is deliberately dependency-free beyond tonic/rustls:
//! - `load_server_tls` builds `ServerTlsConfig` from PEM cert/key paths.
//! - `TransportGuard` is a tokio-Semaphore-backed concurrency limiter plus a
//!   token-bucket rate limiter; both shed with `Status::resource_exhausted`.
//!   It plugs into the existing `AuthInterceptor` chain (bootstrap) so all
//!   services are covered by one guard.
//! - `MESSAGE_SIZE_BOUNDS` is the single source of truth for explicit
//!   server/client channel bounds (no inherited defaults).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use tonic::Status;

/// Explicit message-size bounds (bytes) for server and client channels.
/// #211: set deliberately, never inherited from tonic defaults.
pub const MESSAGE_SIZE_BOUNDS: (usize, usize) = (4 * 1024 * 1024, 4 * 1024 * 1024);

/// Default in-flight RPC cap (shed beyond this). Generous by default: the
/// game's own clients poll `GetState` in tight loops; tune DOWN in prod.
pub const DEFAULT_MAX_CONCURRENT: u32 = 1024;
/// Default RPCs-per-second allowance (token bucket, shed beyond this).
/// Generous by default so real-time polling clients pass; operators tighten
/// via `HAKUREI_RATE_PER_SEC` for internet-facing deployments.
pub const DEFAULT_RATE_PER_SEC: u32 = 100_000;

/// Token bucket + semaphore concurrency gate. Clone-cheap (`Arc` inside).
#[derive(Clone)]
pub struct TransportGuard {
    max_concurrent: u32,
    rate_per_sec: u32,
    in_flight: Arc<AtomicU64>,
    tokens: Arc<AtomicU64>,
    last_refill: Arc<std::sync::Mutex<Instant>>,
}

impl TransportGuard {
    /// Build from env (`HAKUREI_MAX_CONCURRENT`, `HAKUREI_RATE_PER_SEC`) with
    /// the defaults above when unset or unparsable.
    pub fn from_env() -> Self {
        let max_concurrent = std::env::var("HAKUREI_MAX_CONCURRENT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_MAX_CONCURRENT);
        let rate_per_sec = std::env::var("HAKUREI_RATE_PER_SEC")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_RATE_PER_SEC);
        Self::new(max_concurrent, rate_per_sec)
    }

    pub fn new(max_concurrent: u32, rate_per_sec: u32) -> Self {
        Self {
            max_concurrent,
            rate_per_sec,
            in_flight: Arc::new(AtomicU64::new(0)),
            tokens: Arc::new(AtomicU64::new(rate_per_sec as u64)),
            last_refill: Arc::new(std::sync::Mutex::new(Instant::now())),
        }
    }

    /// Acquire one RPC slot. Returns `ResourceExhausted` when the concurrency
    /// cap is hit or the token bucket is empty (rate exceeded).
    pub fn acquire(&self) -> Result<GuardSlot, Status> {
        // Concurrency: cheap atomic in-flight counter (released on drop).
        let cur = self.in_flight.fetch_add(1, Ordering::AcqRel);
        if cur as u32 >= self.max_concurrent {
            self.in_flight.fetch_sub(1, Ordering::AcqRel);
            return Err(Status::resource_exhausted(format!(
                "concurrency cap reached ({})",
                self.max_concurrent
            )));
        }
        // Rate: token bucket refilled lazily from elapsed wall time.
        let mut last = self.last_refill.lock().expect("guard clock");
        let elapsed = last.elapsed().as_secs();
        if elapsed > 0 {
            let add = elapsed * self.rate_per_sec as u64;
            let cap = self.rate_per_sec as u64;
            self.tokens
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |t| {
                    Some((t + add).min(cap))
                })
                .ok();
            *last = Instant::now();
        }
        drop(last);
        let spent = self
            .tokens
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |t| {
                if t == 0 { None } else { Some(t - 1) }
            });
        if spent.is_err() {
            self.in_flight.fetch_sub(1, Ordering::AcqRel);
            return Err(Status::resource_exhausted("rate limit exceeded"));
        }
        Ok(GuardSlot {
            in_flight: self.in_flight.clone(),
        })
    }
}

/// RAII slot: releasing the concurrency counter on drop.
#[derive(Debug)]
pub struct GuardSlot {
    in_flight: Arc<AtomicU64>,
}

impl Drop for GuardSlot {
    fn drop(&mut self) {
        self.in_flight.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Load a `ServerTlsConfig` from PEM cert + key file paths.
///
/// #211: tonic's `Identity::from_pem` accepts raw PEM bytes for both the
/// certificate chain and the private key, so no manual PEM parsing is needed.
pub fn load_server_tls(
    cert_path: &str,
    key_path: &str,
) -> Result<tonic::transport::server::ServerTlsConfig, String> {
    let cert = std::fs::read(cert_path).map_err(|e| format!("read tls cert {cert_path}: {e}"))?;
    let key = std::fs::read(key_path).map_err(|e| format!("read tls key {key_path}: {e}"))?;
    let identity = tonic::transport::Identity::from_pem(cert, key);
    Ok(tonic::transport::server::ServerTlsConfig::new().identity(identity))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_sheds_over_concurrency_cap() {
        let g = TransportGuard::new(1, 1000);
        let s1 = g.acquire().expect("first slot ok");
        let err = g.acquire().expect_err("second must shed");
        assert_eq!(err.code(), tonic::Code::ResourceExhausted);
        drop(s1);
        let _s2 = g.acquire().expect("slot frees after drop");
    }

    #[test]
    fn guard_sheds_when_rate_exhausted() {
        let g = TransportGuard::new(64, 2);
        let _a = g.acquire().expect("token 1");
        let _b = g.acquire().expect("token 2");
        let err = g.acquire().expect_err("bucket empty -> shed");
        assert_eq!(err.code(), tonic::Code::ResourceExhausted);
    }
}
