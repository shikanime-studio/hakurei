---
name: write-tests
description:
  Use to write, change, run or repair a test, with or without Postgres, for the
  rules, the server, the game or the operator.
---

# Write a test

| What you changed                        | Test                                     |
| --------------------------------------- | ---------------------------------------- |
| a function                              | `mod tests` at the end of its file       |
| a rule of a duel                        | `hakurei-core/tests`                     |
| a call, or what is saved                | `hakurei-server/tests/<subject>.rs`      |
| what happens when a server or Postgres stops | `hakurei-server/tests/faults.rs`    |
| the SDK                                 | `hakurei-gameserver/tests`               |
| the operator                            | `hakurei-gameserver-operator/tests`      |
| a file of a pack                        | nothing: `hakurei-content` reads them all |

1. Write down what always holds, as one sentence. That is the name:
   `fn every_place_can_be_reached_on_foot()`.

2. Try every case where there are few: every duel, every level, every feature.

3. For a call, use the server in the same process, as the others do:

   ```rust
   mod common;

   #[tokio::test]
   async fn nobody_moves_the_characters_of_another() {
       let server = common::server();
       let battle = common::start(&server, "alice", common::REIMU).await;
       // …
   }
   ```

   `hakurei-server/tests/common/mod.rs` has the rest: requests, walking to a
   place, switching a feature off.

## With Postgres

Mark such a test, so that the others run without one:

```rust
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
```

```sh
docker run -d --name hakurei-test -p 5432:5432 \
  -e POSTGRES_PASSWORD=test postgres:16
export DATABASE_URL=postgres://postgres:test@localhost:5432/postgres
cargo test -p hakurei-server -- --include-ignored
```

All tests share the database, and run at once. Take new players with
`common::player("name")`, never a fixed name, and count only what they did.

## Rules

- Never wait for a time. Wait for what should happen, with a limit.
- Give the day or the time to what you test. Do not read the clock.
- No test needs the internet.
- Say in the `assert!` which case failed.

## Run less

```sh
cargo test -p hakurei-server --test errands                     # one file
cargo test -p hakurei-core the_default_deck                     # one test
cargo test --workspace --exclude hakurei-app                    # all but the game
```

The tests of the game need `libxkbcommon-dev` and `libxkbcommon-x11-dev`. GitHub
does not run them: run them yourself after a change of `hakurei-app`.

## When a test fails

1. Read which case failed. It is real.
2. Find out which is wrong, the code or the test, and repair that one.
3. If it fails only sometimes, two things run at once that should not. Find them.
   Never run it again until it passes.
4. Never delete, skip or loosen a test to make it pass. If you can't repair it,
   stop, and say what fails.
