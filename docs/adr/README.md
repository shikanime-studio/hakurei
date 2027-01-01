# Decisions

Why Hakurei is as it is. Each page is one decision, with what else was possible. An
accepted one isn't rewritten: a new one replaces it.

| Decision                                                       | What it decides                                    | In the code today |
| -------------------------------------------------------------- | -------------------------------------------------- | ----------------- |
| [ADR-000](000-bootstrapping.md) bootstrapping                  | tools from devlib, issues on GitHub, Rust 2024     | holds, except the stacks of pull requests |
| [ADR-001](001-single-universe.md) single universe              | one Gensokyo, on any number of servers             | holds             |
| [ADR-002](002-dofus-baseline.md) Dofus as the baseline         | a grid, AP and MP, as in Dofus                     | holds             |
| [ADR-003](003-kameo-actors.md) Kameo actors                    | actors in a server, gRPC between servers           | holds             |
| [ADR-004](004-postgres-sqlx.md) Postgres                       | what is saved, and through what                    | holds             |
| [ADR-005](005-transport-crates.md) transport                   | Tonic for the server                               | Tonic holds. ADR-0008 replaced the rest |
| [ADR-0006](0006-auth-interceptor.md) interceptor               | every call is signed in                            | holds. Its `WorldService` is now `BattleService` |
| [ADR-0007](0007-battle-service-rpcs.md) calls and states       | whole states go to clients, not events             | holds             |
| [ADR-0008](0008-gpui-client.md) gpui                           | what the game is made with                         | holds, but the board is drawn with gpui's own 2D elements |
| [ADR-0009](0009-workspace-layering.md) layers                  | which crate may use which                          | holds             |
| [ADR-0010](0010-per-battle-actors.md) an actor for each duel   | duels share nothing                                | holds             |
| [ADR-0011](0011-battle-ownership.md) ownership                 | which server owns a duel, and how it moves         | holds             |
| [ADR-0012](0012-declared-spellcards.md) declared spellcards    | cards that are announced, graze, rest              | holds             |
| [ADR-0013](0013-pure-battle-core.md) pure rules                | no Bevy and no ECS in the rules                    | holds             |
| [ADR-0014](0014-events-between-players.md) events between players | how chat reaches players on other servers       | holds             |
| [ADR-0015](0015-game-server-sdk.md) game server SDK            | what is in `hakurei-gameserver`, and what is not   | holds             |
| [ADR-0016](0016-feature-flags.md) feature flags                | every feature can be switched off                  | holds             |
| [ADR-0017](0017-fault-tolerance.md) faults                     | what happens when something breaks                 | holds             |
| [ADR-0018](0018-downloads.md) downloads                        | the launcher, and art as files beside the game     | holds             |
| [ADR-0019](0019-game-server-operator.md) operator              | clusters of servers on Kubernetes                  | holds             |
| [ADR-0020](0020-content-packs.md) content packs                | content as data files, and scripts                 | holds             |

## Write one

When somebody will ask why, and the code can't answer. Copy
[ADR-0016](0016-feature-flags.md), and take the next number: Status, Date, Context,
Decision, Alternatives, Consequences. Then add it here.
