---
name: write-code
description:
  Use before writing or changing any Rust function in this repository. How to
  split functions, name them, handle what can fail, and what goes in a comment.
---

# Write a function

1. Look for one that exists, in the same crate and in the crates below it. Use
   it. Do not wrap it.
2. Put the new one in the module of its subject. A module begins with `//!` and
   one or two sentences that say what it is for.
3. Give it all it needs as arguments: the time, the chance, the pool. What only
   computes does not read a clock or the environment.
4. If a part of it can be named, make that a private function above it.
5. Put its test in `mod tests` at the end of the file, or in `tests` of the crate
   when it needs a server.
6. Run `cargo clippy -p <crate> --all-targets` and `cargo test -p <crate>`.

```rust
/// How long the day of a moment still lasts.
pub fn left_of_day(now: SystemTime) -> Duration {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    Duration::from_secs(DAY - since.as_secs() % DAY)
}
```

`hakurei-server/src/errands.rs` is a whole module to copy, with its store, and
`hakurei-content/src/errand.rs` is the data that it works on.

## Where it goes

| It is                                          | It goes in                        |
| ---------------------------------------------- | --------------------------------- |
| a rule of a duel                               | `hakurei-core`                    |
| a name, a number, a line of text of the game   | `hakurei-content`, or a pack      |
| what is saved or refused                       | `hakurei-server`                  |
| what any other game would need, too            | `hakurei-gameserver`              |
| what only shows something                      | `hakurei-app`                     |

`hakurei-core`, `hakurei-gameserver`, `hakurei-proto` and `hakurei-script` use no
other crate of ours when they run. `hakurei-agent` never uses `hakurei-server` or
`hakurei-core` then. Never change a `Cargo.toml` against this.

## What can fail

| Do not write                                  | Write                                     |
| --------------------------------------------- | ----------------------------------------- |
| `unwrap()` on what came from outside          | an error that says what is wrong          |
| a `bool` that says why something was refused  | an `enum`, like `Finished` in `errands.rs` |
| `Result<_, String>` in a library that others match on | an `enum` with a case for each way |
| a default when a setting makes no sense       | an error at the start that names the setting |

- A gRPC call answers with a `Status` that fits: `FAILED_PRECONDITION` when it
  can't be done now, `INVALID_ARGUMENT` when it never can, `NOT_FOUND`,
  `ABORTED` when somebody else was faster. Its text is shown to the player.
- `expect("…")` is for what the code above guarantees. The words say why.

## Comments

- Each `pub` item has one, unless its name says it all: what it is for, and what
  who calls it has to know.
- A comment in the code says why, not what. A pitfall of a library belongs there.
- Name a decision as `ADR-0011`, and a page of the docs by its path.
- Plain words and whole sentences. No names of people, no history: Git has it.
