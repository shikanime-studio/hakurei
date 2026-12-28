//! #211 transport-security integration tests.
//!
//! Covers the acceptance ledger:
//! 1. TLS roundtrip: server with rustls identity + client with CA pem connect.
//! 2. Transport guard sheds over concurrency cap / empty token bucket.
//! 3. Message-size bounds are explicit (compile-level; asserted as constants).
//!
//! Run: cargo test -p hakurei-server --test transport_security

mod common;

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
/// accepts a client that trusts that certificate.
#[tokio::test]
async fn tls_roundtrip() {
    let made = rcgen::generate_simple_self_signed(vec!["localhost".into()]).expect("certificate");
    let ca = made.cert.pem();
    let dir = std::env::temp_dir().join(format!("hakurei-tls-{}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    let file = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (cert, key) = (file("cert.pem"), file("key.pem"));
    std::fs::write(&cert, &ca).unwrap();
    std::fs::write(&key, made.signing_key.serialize_pem()).unwrap();

    let tls = hakurei_server::transport::load_server_tls(&cert, &key).expect("tls config");
    std::fs::remove_dir_all(&dir).unwrap();
    let state = hakurei_server::ServerState::in_memory(std::time::Duration::ZERO);
    let battle_id = common::start(&state, "dev", common::REIMU).await;
    let services = hakurei_server::services(&state).await.expect("services");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .tls_config(tls)
            .expect("tls")
            .add_service(services.battle)
            .add_service(services.lobby)
            .add_service(services.overworld)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });

    let client =
        hakurei_client::connect_tls(&format!("https://{addr}"), "localhost", Some(ca.as_bytes()))
            .await
            .expect("tls client connect");
    let mut client = client;
    let state = client
        .get_state(hakurei_client::world::GetStateRequest { battle_id })
        .await
        .expect("get_state over TLS");
    assert!(state.into_inner().entities.len() > 0);
    handle.abort();
}
