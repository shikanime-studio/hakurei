# hakurei-client

How a program talks to the server, without a screen: connecting, with or without TLS,
and `WorldProjection`, a copy of a duel that can only be read. The game and the bots
both use it.

## Run and test it

```sh
cargo test -p hakurei-client
```

## Learn more

- [API](../docs/api.md): the calls
- [Encrypt connections](../docs/transport-tls.md): `connect_tls`
