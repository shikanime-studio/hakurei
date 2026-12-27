# Netcode

The wire contract between the server and every client, as built. The schema is
`hakurei-proto/proto/world/world.proto`, the only copy; the server and every
client use the types that `hakurei-proto` generates from it. The design reasons
are in ADR-0007.

## Transport

- gRPC over HTTP/2 with Tonic, plaintext or TLS
  ([transport-tls.md](../transport-tls.md)).
- Three services share one address and one interceptor.
- Messages are limited to 4 MiB in each direction.
- Clients receive full `World` snapshots. No event type is on the wire.

## `BattleService`

| RPC             | Request                          | Response       | Caller must own            |
| --------------- | -------------------------------- | -------------- | -------------------------- |
| `GetState`      | `battle_id`                      | `World`        | nothing                    |
| `Subscribe`     | `battle_id`                      | stream `World` | nothing                    |
| `Move`          | `actor`, `path`                  | `accepted`     | `actor`                    |
| `CastSpellcard` | `caster`, `card_index`, `target` | `accepted`     | `caster`                   |
| `EndTurn`       | `battle_id`                      | `accepted`     | the active entity          |
| `Reset`         | `battle_id`                      | empty          | a practice battle, as its creator |

- `accepted = false` means the rules rejected the command. The reason is not
  sent.
- `path` lists every cell of the walk, not only the destination. Each cell must
  touch the one before it and costs 1 MP.
- Every request carries the `battle_id` that `SelectCharacter` returned. An
  unknown id is `NOT_FOUND`. Ids are random, and knowing one is enough to watch.
- `accepted = true` means the command is saved.
- `UNAVAILABLE` means the server cannot tell you that the command was saved.
  Read the state again before retrying. It can last a few seconds after a server
  crashed.
- Any server answers for any battle. A `Subscribe` stream survives a battle
  moving between servers, and ends only if its own server stops.
- `World.progress` is set by `GetState` only. `Subscribe` leaves it empty.
- `World.winner` stays unset for a draw, so a client cannot tell a draw from an
  unfinished battle by that field alone.

## `LobbyService`

| RPC               | Purpose                                      |
| ----------------- | -------------------------------------------- |
| `GetSession`      | Return the caller's subject                  |
| `ListCharacters`  | Return Reimu and Marisa, with a `taken` flag |
| `SelectCharacter` | Start or join a battle; see below            |
| `GetProgress`     | Return the caller's XP and level             |

`SelectCharacter` returns `entity` and `battle_id`. Without a `battle_id` in the
request it starts a private battle, the one of the encounter the caller stands
at; elsewhere it fails with `FAILED_PRECONDITION`, unless the server sets
`HAKUREI_SCENARIO`. With a `battle_id`, it takes a
character over in that battle, and fails with `ALREADY_EXISTS` if another player
picked it or `FAILED_PRECONDITION` if the battle has begun. A deck or build that
the caller's level does not allow is `INVALID_ARGUMENT`.

## `OverworldService`

| RPC             | Purpose                                                             |
| --------------- | ------------------------------------------------------------------- |
| `GetLocation`   | Return the caller's zone, cell and the place they can use there     |
| `Walk`          | Walk to a cell; walking to an exit leads to the zone behind it      |
| `Travel`        | Walk to the exit to a linked zone and through it                    |
| `GiveUp`        | Leave the unfinished battle and return to the shrine                |
| `GetZoneRoster` | Return the caller's location and up to 200 other players near them  |

New players start in the shrine. The server checks each walk against the zone's
map in `hakurei-content`; the client has the same maps, so only positions are on
the wire. A walk that is not possible is `FAILED_PRECONDITION`. Players show up
in a roster for a minute after their own last request for one.

A player who starts a battle at an encounter is tied to it: `Location` names it in
`battle_id`, and walks, travels and new battles are refused until it ends or the
player gives up, which deletes it. `Reset` is refused too: to fight again, they
challenge the encounter again. A client that signs in subscribes to that battle again. Practice
battles, and friends who join a battle, are not tied. Neither is anyone on a
server without a database.

The server itself brings players back to the shrine when they lose a battle.
Clients see that in the next roster.

## `StoryService`

| RPC          | Purpose                                               |
| ------------ | ----------------------------------------------------- |
| `GetStory`   | Return the last story step the caller finished        |
| `FinishTalk` | Finish the current step, if it is a talk at this spot |

Story duels have no RPC. `SelectCharacter` starts them, and winning the battle
finishes their step ([story.md](../design/story.md)).

## Identity

- With SSO on, clients send `authorization: Bearer <id token>`. The `sub` claim
  is the subject. A handler returns `UNAUTHENTICATED` when no subject is
  present.
- In dev mode every caller is `dev`. Test clients that need several players send
  an `x-hakurei-subject` header instead.

## Changing the contract

1. Edit `hakurei-proto/proto/world/world.proto`.
2. Add fields; do not renumber or reuse them.
3. Keep rules in `step`. A handler authenticates, checks ownership, and maps
   types.
4. Update this page.

## Smoke test

Against a running server in dev mode:

```sh
cargo run -p hakurei-server --example smoke -- --addr http://127.0.0.1:50051
```

It starts a private battle, reads the state, asks to move entity 0 and reads the
state again.
