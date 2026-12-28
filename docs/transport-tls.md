# Production Transport Setup (#211)

The hakurei server binds `0.0.0.0:50051` in plaintext by default. Production
deployments MUST use one of:

## Option A: Built-in TLS (available now)

Pass `--tls-cert` and `--tls-key` (PEM). The server speaks TLS 1.2+ via rustls
(ring provider):

```sh
./hakurei-server --addr 0.0.0.0:50051 \
  --tls-cert /etc/hakurei/tls.crt \
  --tls-key /etc/hakurei/tls.key
```

Clients dial with `hakurei_client::connect_tls(addr, domain, ca_pem)`, trusting
your CA (`ca_pem = Some(pem_bytes)`) or the system roots (`None` with
`tls-native-roots` style setup):

```rust
let client = hakurei_client::connect_tls(
    "https://hakurei.example.com:50051",
    "hakurei.example.com",
    Some(&ca_pem),
).await?;
```

## Option B: Network-Level Encryption

Bind to a loopback address and proxy externally:

```sh
hakurei-server --addr 127.0.0.1:50051
# Deploy a reverse proxy (nginx, envoy, HAProxy) that terminates TLS
# and forwards to 127.0.0.1:50051.
```

## Option C: Network Boundary

Deploy the server in a private subnet with network-level encryption (mTLS,
wireguard, cloud VPC). The server trusts internal traffic.

## Rate / concurrency limits

All RPCs sit behind a transport guard ( shedding `ResourceExhausted`):

- `HAKUREI_MAX_CONCURRENT` (default 1024) — in-flight RPC cap.
- `HAKUREI_RATE_PER_SEC` (default 100000) — token-bucket refill rate.

Defaults are deliberately generous (the game clients poll `GetState`
continuously); tighten both for internet-facing deployments. A burst beyond
either returns `Status::resource_exhausted` (verified in
`tests/transport_security.rs`).

## Message-size bounds

Server and client channels use explicit 4 MiB decode/encode bounds
(`hakurei_server::transport::MESSAGE_SIZE_BOUNDS` mirrors
`hakurei_client::MESSAGE_SIZE_BOUNDS`). Oversized messages fail fast instead of
inheriting defaults.

## Dev-mode exposure guard

Binding a non-loopback address with `SSO_ISSUER_URL` unset (unauthenticated dev
mode) **fails startup**. Override deliberately with `--allow-insecure`:

```sh
# Dev (loopback, no warning)
./hakurei-server --addr 127.0.0.1:50051

# Dev exposed to LAN (explicit opt-in, warns)
./hakurei-server --addr 192.168.1.10:50051 --allow-insecure

# Production: SSO configured + TLS
SSO_ISSUER_URL=https://your-idp.example.com \
./hakurei-server --addr 0.0.0.0:50051 \
  --tls-cert /etc/hakurei/tls.crt --tls-key /etc/hakurei/tls.key
```

## Between servers

Servers that share a database pass requests on to each other in plain HTTP, with
the player's token (ADR-0011). There is no built-in TLS for this: the server
refuses to start with both `--tls-cert` and `HAKUREI_NODE_URL`. Terminate TLS in
front of the servers (option B), and keep the network between them private or
encrypt it with a service mesh (option C).
