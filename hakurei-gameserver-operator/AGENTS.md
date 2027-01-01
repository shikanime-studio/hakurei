# hakurei-gameserver-operator

Runs clusters of servers of the SDK on Kubernetes, from a `GameCluster`.

Read the `AGENTS.md` of the root and the `README.md` here first. ADR-0019 in
`docs/adr` says what it leaves to others.

```sh
cargo clippy -p hakurei-gameserver-operator --all-targets
cargo test -p hakurei-gameserver-operator
kind create cluster && \
  cargo test -p hakurei-gameserver-operator -- --include-ignored
```

## Where things are

| Path | What |
| --- | --- |
| `src/resource.rs` | `GameCluster`, and what it says of itself |
| `src/scale.rs` | how many servers there should be. It only computes |
| `src/objects.rs` | what is made in Kubernetes |
| `src/controller.rs` | looks, compares, changes |
| `src/ask.rs` | asks a server how busy it is |
| `manifests/operator` | how it is installed |

## Careful

- Its tests with `--include-ignored` change the cluster of the current `kubectl`
  context. Look which one that is first. Use only one that was made for it.

- The game goes on without it. Never make a server wait for it.

- It knows no more of Hakurei than the SDK does, and never reads a Secret.

- After a change of `src/resource.rs`, write the definition again:

  ```sh
  cargo run -p hakurei-gameserver-operator -- crd > manifests/operator/crd.yaml
  ```
