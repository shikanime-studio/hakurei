# hakurei-proto

The gRPC schema, [`world.proto`](proto/world/world.proto), and the Rust types made
from it. The server and every client use these, so they can't drift apart.

Building it needs `protoc`, from `protobuf-compiler` or the Nix shell.

## Run and test it

```sh
cargo build -p hakurei-proto
```

## Learn more

- [API](../docs/api.md): every call, in words
- [ADR-0007](../docs/adr/0007-battle-service-rpcs.md): why it looks like this
