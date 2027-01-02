# Hakurei

An online game with turn-based duels on a grid, in the world of Touhou: one Cargo
workspace, in Rust, on Kameo, Tonic, Postgres and gpui.

This file is short on purpose. Read all of it. Then read the `AGENTS.md` of the
folder that you change, and the skill for your task.

## Do this for every task

1. Find the folder in [Where things are](#where-things-are).
2. Read the `AGENTS.md` in it, if it has one.
3. Read the skill for the task, in [Skills](#skills).
4. Find code that already does something like it, and copy its shape.
5. Make the smallest change that does the task. Leave the rest as it is.
6. Run `clippy` and `test` for each crate that you changed.
7. Finish with [the skill `finish-change`](.agents/skills/finish-change/SKILL.md).

If you are not sure what is asked, or a check still fails after three tries, stop
and say so. Never guess the name of a function, a card or a file: search for it
with `git grep`.

## Commands

Run them from the root. Put any crate after `-p`.

```sh
cargo run -p hakurei-server -- --addr 127.0.0.1:50051   # the server, in memory
cargo run -p hakurei-app                                # the game
cargo clippy -p hakurei-core --all-targets              # types and rules
cargo test -p hakurei-core                              # tests without a database
DATABASE_URL=postgres://… \
  cargo test -p hakurei-server -- --include-ignored     # those with one, too
nix fmt                                                 # formats everything
```

With Nix, `nix develop --no-pure-eval` or `direnv allow` brings the tools.

## Where things are

| Folder                        | What                                                   |
| ----------------------------- | ------------------------------------------------------ |
| `hakurei-core`                | the rules of a duel, as one pure function              |
| `hakurei-content`             | the land, people, duels, items. Reads the packs        |
| `packs`                       | content packs: most characters, duels and the story    |
| `hakurei-proto`               | the gRPC schema, the only copy                         |
| `hakurei-server`              | the game's services, and what is saved                 |
| `hakurei-gameserver`          | the SDK below it: rooms, ownership, sign-in, telemetry |
| `hakurei-gameserver-operator` | runs clusters of these servers on Kubernetes           |
| `hakurei-app`                 | the game on the screen                                 |
| `hakurei-client`              | how programs talk to the server, without a screen      |
| `hakurei-login`               | sign-in of the game and the launcher                   |
| `hakurei-launcher`, `hakurei-downloads` | how players get the game                     |
| `hakurei-agent`, `hakurei-playtest` | a player without a person, and matches of them   |
| `hakurei-script`, `hakurei-script-host`, `pack-scripts` | scripts of packs, in WebAssembly |
| `hakurei-docs`                | tests what you read here, and every link of the docs   |
| `docs`                        | for people: how to play, build and run it, and why     |
| `manifests`, `flake.nix`, `.github` | how it is built and deployed. Leave it, unless asked |

## Skills

A skill is a Markdown file with steps, examples and rules. Open it before you
start.

| Task                                          | Read                              |
| --------------------------------------------- | --------------------------------- |
| write any function                            | [write-code](.agents/skills/write-code/SKILL.md) |
| change a rule, a card, a boss or the AI       | [change-rules](.agents/skills/change-rules/SKILL.md) |
| add a person, a duel, a place, a line of story | [add-content](.agents/skills/add-content/SKILL.md) |
| add a feature that players can use            | [add-feature](.agents/skills/add-feature/SKILL.md) |
| add or change a call between client and server | [change-the-wire](.agents/skills/change-the-wire/SKILL.md) |
| add or change a table                         | [change-database](.agents/skills/change-database/SKILL.md) |
| change a window, a key, a picture             | [change-the-screen](.agents/skills/change-the-screen/SKILL.md) |
| write or repair a test                        | [write-tests](.agents/skills/write-tests/SKILL.md) |
| write or move a page of the docs              | [write-docs](.agents/skills/write-docs/SKILL.md) |
| check, commit, open a pull request            | [finish-change](.agents/skills/finish-change/SKILL.md) |

## Always

- **The server decides.** A client sends what it wants to do, and shows what
  comes back.
- **Keep every rule of a duel in `hakurei_core::world::step`.** Nothing else
  changes a `World`.
- **Give each feature a flag.** Off stops what is new, and nobody loses anything.
- **Save before you answer.** What a duel changes elsewhere is saved in the same
  transaction as the duel.
- **Say what fails**, in words that help the player.
- **Change the docs** in the same pull request as the code.

## Never

- Never edit a migration that is on `main`, not even a comment in it. Servers
  compare it with what they ran, and refuse to start.
- Never rename a step of the story, or give a `class` another number. Both are
  saved with players and battles.
- Never renumber or reuse a field of `world.proto`.
- Never delete `Cargo.lock`, or update more of it than the task needs.
- Never skip, loosen or delete a test, or change what a balance test expects, to
  get past it.
- Never send a player the sign-in subject of another one. Use `Player`.
- Never use anything taken out of the Touhou games, or another fan's work.
- Never touch what runs: no `kubectl` on a cluster that is not your own, no push
  to `main`, no tag.
- Never write a secret, a player's subject, or a security problem that is not
  fixed, in the code, a test, a commit or the docs. This repository is public.
- Never change `docs/design/NORTH-STAR.md` or add a dependency without asking.

## When a check fails

| It says                                        | Do                                          |
| ---------------------------------------------- | ------------------------------------------- |
| `Could not find protoc`                        | install `protobuf-compiler`, or use the Nix shell |
| `DATABASE_URL is not set`                      | start Postgres: the skill `write-tests`     |
| `the_land_is_always_the_same`                  | the land moved. If that was the task, put the new sum there |
| `the_shipped_flags_are_all_features_switched_on` | add the flag to `manifests/base/flags.json` |
| `content packs: …` when the server starts      | a file in `packs` is wrong. It says which   |
| `leveled_population_balance_gate`              | the skill `change-rules`                    |
| `ENOATTR` while the game compiles              | keep `libc` below 0.2.190 in `Cargo.lock`   |
| `is not there`, from `hakurei-docs`            | a page names a file that moved. Correct the page |
