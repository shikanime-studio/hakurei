# ADR-0017: Supervised actors and the faults around them

Status: Proposed

Date: 2026-12-28

## Context

ADR-003 chose Kameo so that the server is fault tolerant without its own actor
system, but nothing used Kameo's supervision. A room whose rules panicked stopped
until somebody asked for it again, and without a database it was gone. The tasks
that renew the lease and hear the other servers had nobody to start them again.

Tests that take the database away showed a second problem. When its machine
vanished without closing its connections, the servers waited on them and no
battle ever went on, although a new database was there.

## Decision

**Actors fail, supervisors restart them.** A room does not repair itself. When
its rules panic, or the database does not say whether a change is saved, its
actor fails. Its supervisor starts it again at once, and it reads the last saved
state. Requests that wait and clients that watch stay with it. Only the command
that caused a panic is refused.

**One supervisor for each room.** Kameo 0.22 never forgets the children of a
supervisor, so one for all rooms would grow until the server stops.

**A room that keeps failing rests.** After 5 restarts without 30 quiet seconds it
stops for 30 seconds. Players can still give it up. The other rooms go on.

**Endless work is supervised as well.** The lease, the unloading of rooms, the
events between servers and the health report are actors that start again after a
panic, one second later.

**Every wait for the database ends.** Connections, tests of connections,
statements and saves have limits of a few seconds. A listening connection is
tested when it is quiet. The servers use sqlx's pool through `pg::Pool`, because
sqlx alone waits forever for a silent database when a connection comes back. A
server that starts waits a minute for its database.

**Between servers, Postgres still decides.** Supervision works inside one
process. When a whole server is lost, its supervisors are lost too, and ADR-0011
applies: the others take its battles over from their rows. Kameo's remote actors
could report the loss, but not decide who continues (ADR-003).

**A server says when it is of no use.** The standard gRPC health service answers
`ready` with `NOT_SERVING` while a server has no lease or is stopping, so that
Kubernetes sends players elsewhere. Clients connect anew after a failure.

## What a fault costs

| Fault                                | Players notice                              |
| ------------------------------------ | ------------------------------------------- |
| A bug in one command                 | That command fails                          |
| A bug that strikes each time         | That battle rests, and can be given up      |
| A server is updated                  | Nothing, or one new connection              |
| A server crashes or is cut off       | Up to about 6 seconds without its battles   |
| Postgres restarts                    | A pause until it is back                    |
| Postgres moves to another machine    | A pause until it is back, plus some seconds |
| All servers die                      | A pause until one is back                   |
| Postgres loses data                  | That data is gone                           |

Each row but the last is a test, in `hakurei-gameserver/tests/crashes.rs`,
`hakurei-server/tests/cluster.rs` or `hakurei-server/tests/faults.rs`.

## Alternatives

- **One supervisor for all rooms.** The usual tree, but see above.
- **Catching panics around each command.** Less to restart, but a room whose save
  is uncertain needs a restart anyway, and this keeps one way to recover.
- **Ending the process on each failure.** Simple, but one battle's bug would
  disturb every other.

## Consequences

- How long a pause lasts is up to the cluster. On a test cluster of three
  machines, losing the one with the primary database took it away for 75 to 160
  seconds. Kubernetes needed about 50 of them to notice.
- The answered commands are as safe as the database. A second copy of Postgres
  has to be synchronous, or a failover can lose the last seconds. Backups are
  needed for everything else.
- After a restart, Kameo's weak references to an actor no longer work, so a room
  keeps its timer inside itself and never sends messages to itself.
- `UNAVAILABLE` still means that nobody can tell whether the command was saved.
  `INTERNAL` means that it failed and changed nothing.
- An older server starts although a newer one has migrated the tables. Migrations
  have to stay readable for the version before.
- Kubernetes probes over gRPC do not work with `--tls-cert`.
