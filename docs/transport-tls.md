## Production Transport Setup

The hakurei server binds `0.0.0.0:50051` in plaintext by default.
Production deployments MUST use one of:

### Option A: Network-Level Encryption

Bind to a loopback address and proxy externally:

```sh
export HAKUREI_ADDR=127.0.0.1:50051
# Deploy a reverse proxy (nginx, envoy, HAProxy) that terminates TLS
# and forwards to 127.0.0.1:50051.
```

### Option B: Built-in TLS (future)

Once `tonic` TLS support is enabled (requires resolving the shared-dependency
conflict with `hakurei-client`), pass `--tls-cert` and `--tls-key`:

```sh
./hakurei-server --addr 0.0.0.0:50051 \
  --tls-cert /etc/hakurei/tls.crt \
  --tls-key /etc/hakurei/tls.key
```

### Option C: Network Boundary

Deploy the server in a private subnet with network-level encryption (mTLS,
wireguard, cloud VPC). The server trusts internal traffic.

## Development Mode

When `SSO_ISSUER_URL` is unset, the server emits a warning on non-loopback
binds — dev mode has no authentication and should never be exposed publicly.

```sh
# Dev (loopback only, no warning)
export HAKUREI_ADDR=127.0.0.1:50051
# OR
export SSO_ISSUER_URL=https://your-idp.example.com
```
