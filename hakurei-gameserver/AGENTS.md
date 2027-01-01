# hakurei-gameserver

The SDK below the server: rooms that are saved, one owner for each, events,
sign-in, telemetry, flags. It knows nothing of Hakurei.

Read the `AGENTS.md` of the root and the `README.md` here first. ADR-0011, ADR-0015
and ADR-0017 in `docs/adr` say why it is as it is.

```sh
cargo clippy -p hakurei-gameserver --all-targets
cargo test -p hakurei-gameserver -- --include-ignored     # with DATABASE_URL
cargo test -p hakurei-server -- --include-ignored         # who uses it
```

## Where things are

| Path | What |
| --- | --- |
| `src/rooms.rs`, `src/room.rs` | what a game uses: `Rooms`, `Room`, `Game`, `Command` |
| `src/actor.rs` | one room, and what starts it again |
| `src/cluster.rs` | which server owns a room |
| `src/store.rs`, `schema.sql` | how a room is saved |
| `src/pg.rs` | connections that give up in time |
| `src/post.rs` | events to a player, on any server |
| `src/auth.rs` | sign-in tokens |
| `tests/nim.rs` | a small game with all of it. Copy from it |

## Careful

- It uses no other crate of ours. A word of Hakurei in it is a mistake.
- Save first, answer then. When it is not sure that something was saved, a room
  stops, and starts again from its row.
- Each room has a supervisor of its own: one in Kameo never forgets its children.
- Take connections from `pg::Pool`. Those of sqlx can wait forever.
- Anything on a limit, a wait or a restart needs a test in `tests/crashes.rs` or
  `tests/silence.rs`.
