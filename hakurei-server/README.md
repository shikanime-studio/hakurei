# hakurei-server

The game server. It decides everything: where players are, what happens in duels, and
what they own. It is built on [hakurei-gameserver](../hakurei-gameserver/README.md),
which keeps the duels, and holds what is Hakurei's own.

Without a database it forgets everything when it stops, and some features are off.

## Run and test it

```sh
cargo run -p hakurei-server -- --addr 127.0.0.1:50051
cargo test -p hakurei-server                              # without a database
DATABASE_URL=postgres://… \
  cargo test -p hakurei-server -- --include-ignored       # with one
```

## Learn more

- [Settings](../docs/settings.md): variables and flags
- [Architecture](../docs/design/architecture.md): how the parts work together
- [API](../docs/api.md): what it offers
