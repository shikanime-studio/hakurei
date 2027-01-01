# hakurei-server

What is Hakurei's own on the server: the gRPC services, the duels as rooms of the
SDK, and everything that is saved.

Read the `AGENTS.md` of the root first. For a call, read
[the skill `change-the-wire`](../.agents/skills/change-the-wire/SKILL.md), and for a
table [`change-database`](../.agents/skills/change-database/SKILL.md).

```sh
cargo run -p hakurei-server -- --addr 127.0.0.1:50051
cargo clippy -p hakurei-server --all-targets
cargo test -p hakurei-server                          # without a database
cargo test -p hakurei-server -- --include-ignored     # with DATABASE_URL
```

## Copy from

| To make | Copy |
| --- | --- |
| a service | `src/errand_service.rs` |
| what is saved for it | `src/errands.rs`, with `migrations/0038_create_errand.sql` |
| a test of both | `tests/errands.rs` |

## Where things are

| Path | What |
| --- | --- |
| `src/bootstrap.rs` | puts everything together, and reads the settings |
| `src/battle.rs` | one duel: who sits where, limits, results |
| `src/battles.rs` | duels as rooms: what can be asked, and what a duel changes elsewhere |
| `src/lobby.rs` | starts and joins a duel |
| `src/social.rs` | names, chat, groups, friends, guilds. `caller` says who asks |
| `src/features.rs` | what is switched off |
| `migrations` | the tables |
| `tests/common` | a server, players and a walk for tests |

The whole list is at the top of `src/lib.rs`.

## Careful

- A file in `migrations` that is on `main` never changes.
- Another server may own the duel: pass the request on, as
  `src/battle_service.rs` does.
- What a duel changes elsewhere goes through `BattleRules::settle`, in the
  transaction that saves it.
- Without `DATABASE_URL` there is no store. Each call has an answer for that.
- Refuse in `features.require` before anything new begins.
