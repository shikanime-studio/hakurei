# Checks

What GitHub runs, and when. The workflows are in `.github/workflows`.

| Workflow        | Runs on                  | What                                               |
| --------------- | ------------------------ | -------------------------------------------------- |
| **Integration** | pull requests, and the merge queue            | calls the others below, and sums them up in the queue                         |
| **Nix**         | pull requests, releases  | `nix flake check`, and builds every package        |
| **Test**        | pull requests            | all tests but those of the game, with Postgres and a Kubernetes cluster |
| **App**         | pull requests, releases  | the game, its launcher and the installers, for Windows, macOS and Linux |
| **Skaffold**    | pull requests, releases  | the image of the server. Pull requests only render the manifests |
| **Release**     | `main`, and `vX.Y.Z` tags | the images, and for a tag a GitHub Release        |

A pull request reaches `main` through the merge queue: it is checked once more,
together with those before it, and then squashed. **Release** doesn't build the
packages again that the queue has just built. When all of it has passed, it moves the
branch `release-unstable` to that commit.

## Run them yourself

| Check    | Command                                                                       |
| -------- | ----------------------------------------------------------------------------- |
| tests    | `cargo test --workspace --exclude hakurei-app -- --include-ignored`           |
| the game, which GitHub does not test | `cargo test -p hakurei-app`                                                   |
| rules    | `cargo clippy -p hakurei-core --all-targets`                                  |
| pages    | `cargo test -p hakurei-docs`                                                  |
| format, and all of Nix | `nix flake check --no-pure-eval`                                |

Tests that are ignored by default need `DATABASE_URL`, and those of the operator a
cluster. See [Test it](../develop.md#test-it).

## What a release holds

- The image of the server, `hakurei-server`.
- The image of the download server, `hakurei-downloads`, with the game, the launcher,
  `packs` and the art in `hakurei-app/assets/content`.

**Release** doesn't build the game again while nothing that it is made of has
changed. [ADR-0018](../adr/0018-downloads.md) says why.

## Change a workflow

They are written by hand. Their shape is that of
[shikanime-labs/template](https://github.com/shikanime-labs/template).

- **Nix** is a copy. Change it in the template.
- **App** and **Test** are our own.
- Actions are pinned by commit, and Renovate moves the pins.
- **Skaffold** frees disk space with `purge-level: cleave`. Deeper levels remove the
  emulator that the build for arm64 needs.
