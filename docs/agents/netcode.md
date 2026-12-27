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

| RPC             | Request                          | Response       | Caller must own                                        |
| --------------- | -------------------------------- | -------------- | ------------------------------------------------------ |
| `GetState`      | `battle_id`                      | `World`        | nothing                                                |
| `Subscribe`     | `battle_id`                      | stream `World` | nothing                                                |
| `Move`          | `actor`, `path`                  | `accepted`     | `actor`                                                |
| `CastSpellcard` | `caster`, `card_index`, `target` | `accepted`     | `caster`                                               |
| `EndTurn`       | `battle_id`                      | `accepted`     | the active entity                                      |
| `Reset`         | `battle_id`                      | empty          | any entity in the battle, or the private battle itself |

- `accepted = false` means the rules rejected the command. The reason is not
  sent.
- `path` lists every cell of the walk, not only the destination. Each cell must
  touch the one before it and costs 1 MP.
- `battle_id` is optional everywhere. Absent or 0 means the shared battle. The
  current server attaches no registry, so it ignores any other value.
- `World.progress` is set by `GetState` only. `Subscribe` leaves it empty.
- `World.winner` stays unset for a draw, so a client cannot tell a draw from an
  unfinished battle by that field alone.

## `LobbyService`

| RPC               | Purpose                                        |
| ----------------- | ---------------------------------------------- |
| `GetSession`      | Return the caller's subject                    |
| `ListCharacters`  | Return Reimu and Marisa, with a `taken` flag   |
| `SelectCharacter` | Bind an entity to the caller; returns `entity` |
| `GetProgress`     | Return the caller's XP and level               |

`SelectCharacter` fails with `ALREADY_EXISTS` if another subject owns the
entity. `declared_cards` and `spell_points` are checked and applied only when a
battle registry is attached.

## `OverworldService`

| RPC                | Purpose                                                          |
| ------------------ | ---------------------------------------------------------------- |
| `GetLocation`      | Return the caller's zone; new subjects start at `hakurei_shrine` |
| `Travel`           | Move to an adjacent zone                                         |
| `EngageEncounter`  | Return the scenario name of the current zone; starts no battle   |
| `ResolveEncounter` | On defeat, move the caller back to the shrine                    |
| `GetZoneRoster`    | List the subjects in the caller's zone                           |

The desktop client uses only `GetLocation` and `Travel`.

## Identity

- With SSO on, clients send `authorization: Bearer <id token>`. The `sub` claim
  is the subject. A handler returns `UNAUTHENTICATED` when no subject is present.
- In dev mode every caller is `dev`. Test clients that need several players send
  an `x-hakurei-subject` header instead.

## Changing the contract

1. Edit the server's proto, then copy the same change to the client's proto.
2. Add fields; do not renumber or reuse them.
3. Keep rules in `step`. A handler authenticates, checks ownership, and maps
   types.
4. Update this page.

## Smoke test

Against a freshly started server:

```sh
cargo run -p hakurei-server --example smoke -- --addr http://127.0.0.1:50051
```

It reads the state, asks to move entity 0 and reads the state again. The move is
a real command, so do not run it against a battle someone is playing.
