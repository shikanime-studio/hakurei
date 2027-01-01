# hakurei-downloads

Gives the launcher to anybody, and the game to who signed in. It serves one
release, from a folder.

Read the `AGENTS.md` of the root first, and ADR-0018 in `docs/adr`. The other side
is `hakurei-launcher`.

```sh
cargo clippy -p hakurei-downloads --all-targets
cargo test -p hakurei-downloads
```

## Where things are

| Path | What |
| --- | --- |
| `src/lib.rs` | the addresses, and who may have what |
| `src/release.rs` | reads the folder of the release |
| `src/page.rs` | the page with the installers |
| `tests/sign_in.rs` | who gets what. Copy from it |

## Careful

- Launchers that are out ask for these addresses. Never change one.
- The game is only for who signed in. A test has to show it for a new address.
- `page.rs` writes HTML by hand: everything goes through `escape`.
