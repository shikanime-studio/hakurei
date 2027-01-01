# Encrypt connections

Set a server up so that nobody between it and a player can read or change what they
say, and so that it knows who each player is.

## Before you begin

- An OIDC issuer, and a client in it for the game
- A certificate that the players' computers trust, unless a proxy has one

> **Caution:** Don't let others reach a server without both. Without sign-in, a
> caller says who they are, and the server believes it.

## Turn on sign-in

Set all three, so that the server doesn't start without the keys of the issuer:

```sh
SSO_ISSUER_URL=https://accounts.example.com
SSO_CLIENT_ID=hakurei
SSO_FAIL_CLOSED=1
```

A server without `SSO_ISSUER_URL` only listens on your own computer. It refuses any
other address, unless you start it with `--allow-insecure`. That is for tests in a
network of your own.

## Encrypt

Choose one.

### In the server

For one server that players reach directly. Give it the certificate and its key, as
PEM:

```sh
hakurei-server --addr 0.0.0.0:50051 \
  --tls-cert /etc/hakurei/tls.crt \
  --tls-key /etc/hakurei/tls.key
```

It needs both, and doesn't work with `HAKUREI_NODE_URL`, which several servers need.

### In front of it

For several servers, or when you have a proxy already. It has to speak gRPC, which
is HTTP/2, and to keep streams open.

1. Let the server listen where only the proxy reaches it, such as `127.0.0.1:50051`.
2. Let the proxy end TLS, and pass on to it.

Servers that share a database pass calls on to each other in plain HTTP, with the
token of the player. Keep the network between them private, or encrypt it with a
service mesh.

## Connect to it

Give the game an address that begins with `https://`, in the window **Settings** or
as `HAKUREI_SERVER`. It trusts certificates of public authorities.

A program in Rust can trust one of your own:

```rust
let client = hakurei_client::connect_tls(
    "https://hakurei.example.com:50051",
    "hakurei.example.com",
    Some(&ca_pem),
).await?;
```

## Limit the load

`HAKUREI_MAX_CONCURRENT` and `HAKUREI_RATE_PER_SEC` are for the whole server, not for
each player. A call over the limit gets `ResourceExhausted`. The defaults are wide:
lower them on a server that the internet reaches.

A message has at most 4 MiB, in both directions.

## What's next

- [Settings](settings.md)
- [Kubernetes operator](../hakurei-gameserver-operator/README.md)
