# hakurei-launcher

What players install. It signs them in, downloads the game, keeps both up to date,
and starts the game.

Read the `AGENTS.md` of the root first, and ADR-0018 in `docs/adr`. The other side
is `hakurei-downloads`.

```sh
cargo clippy -p hakurei-launcher --all-targets --all-features
cargo test -p hakurei-launcher
```

How to try it with a release of your own is in "Run the launcher" of
`docs/develop.md`.

## Where things are

| Path | What |
| --- | --- |
| `src/update.rs` | what has to be done, in order |
| `src/install.rs` | the folder with the launcher and the game |
| `src/downloads.rs` | what the download server offers |
| `src/session.rs` | the same, with the answers of the player |
| `src/window.rs` | shows it, with the feature `window`. Else the terminal does |
| `src/tests.rs` | all tests, with a small download server |
| `installer` | how it gets on a computer |

## Careful

- An old launcher has to be able to bring itself up to date. What the server
  answers can only grow.
- A download that breaks off leaves the game as it was. Check the sum before a file
  takes its place.
- Windows does not write over a program that runs: it is renamed first.
- A part of the game that did not change is not downloaded again.
