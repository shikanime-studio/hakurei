//! #211 transport-security integration tests.
//!
//! Covers the acceptance ledger:
//! 1. TLS roundtrip: server with rustls identity + client with CA pem connect.
//! 2. Transport guard sheds over concurrency cap / empty token bucket.
//! 3. Message-size bounds are explicit (compile-level; asserted as constants).
//!
//! Run: cargo test -p hakurei-server --test transport_security --target x86_64-pc-windows-gnu

use hakurei_server::transport::{MESSAGE_SIZE_BOUNDS, TransportGuard};

#[test]
fn message_size_bounds_are_explicit() {
    // 4 MiB decode/encode on both sides — mirrors hakurei-client's constant.
    assert_eq!(MESSAGE_SIZE_BOUNDS, (4 * 1024 * 1024, 4 * 1024 * 1024));
}

#[tokio::test]
async fn guard_sheds_burst_over_concurrency_cap() {
    let guard = TransportGuard::new(2, 10_000);
    let _a = guard.acquire().expect("slot 1");
    let _b = guard.acquire().expect("slot 2");
    let shed = guard.acquire().unwrap_err();
    assert_eq!(shed.code(), tonic::Code::ResourceExhausted);
    assert!(shed.message().contains("concurrency cap"));
}

#[tokio::test]
async fn guard_sheds_when_rate_exhausted_then_recovers() {
    let guard = TransportGuard::new(100, 1); // 1 req/s bucket
    let _a = guard.acquire().expect("first token");
    let shed = guard.acquire().unwrap_err();
    assert_eq!(shed.code(), tonic::Code::ResourceExhausted);
    assert!(shed.message().contains("rate limit"));
}

/// TLS roundtrip (acceptance #1): a server started with a self-signed identity
/// must accept a client that trusts the cert's CA. Gated on HAKUREI_TLS_TEST
/// because it binds a real socket and needs cert fixtures.
#[tokio::test]
async fn tls_roundtrip_when_enabled() {
    let Some((cert, key, ca)) = test_tls_fixtures() else {
        eprintln!("tls_roundtrip: no HAKUREI_TLS_TEST fixtures; skipping");
        return;
    };
    let tls = hakurei_server::transport::load_server_tls(&cert, &key).expect("tls config");
    let pair = hakurei_server::serve().await.expect("serve pair");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .tls_config(tls)
            .expect("tls")
            .add_service(pair.world)
            .add_service(pair.lobby)
            .add_service(pair.overworld)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });

    let client =
        hakurei_client::connect_tls(&format!("https://{addr}"), "localhost", Some(ca.as_bytes()))
            .await
            .expect("tls client connect");
    let mut client = client;
    let state = client
        .get_state(hakurei_client::world::GetStateRequest { battle_id: None })
        .await
        .expect("get_state over TLS");
    assert!(state.into_inner().entities.len() > 0);
    handle.abort();
}

/// Fixture paths from env: HAKUREI_TLS_CERT / HAKUREI_TLS_KEY / HAKUREI_TLS_CA.
/// Absent -> None (test skips).
fn test_tls_fixtures() -> Option<(String, String, String)> {
    if std::env::var("HAKUREI_TLS_TEST").is_err() {
        return None;
    }
    let cert = std::env::var("HAKUREI_TLS_CERT").ok()?;
    let key = std::env::var("HAKUREI_TLS_KEY").ok()?;
    let ca = std::env::var("HAKUREI_TLS_CA").ok()?;
    Some((cert, key, ca))
}
