# ADR-0014: Events between players

Status: Accepted

Date: 2026-12-28

## Context

Players meet in the overworld, but cannot speak, form a group or fight together
from the client. Those features need two things that did not exist: a way for
players to refer to each other, and a way to reach a player who is connected to
another server (ADR-0011). Positions are polled once a second, which is too slow
for a conversation and too costly for every new feature.

## Decision

**Identity.** Each account has a number that never changes and a name the player
chooses. Only these go to other players. The sign-in subject stays on the server.
Names are ASCII, so that two names cannot look the same, and the name of a player
who chose none contains a space, so nobody can take it.

**Delivery.** A client keeps one `Listen` stream open. To reach a player, a
server sends a Postgres notification with the event and the numbers of those it
is for. Every server hears it and passes it to the listeners it has. The sender
hears their own message the same way, so all see one order.

**Nothing is kept.** Events are for those who listen now. Chat is not stored or
logged. A feature whose state matters, such as a group, keeps it in a table and
uses events only to say that it changed. Its clients read the table each time
they start to listen.

## Alternatives

- **Servers call each other over gRPC.** They know each other's addresses, but
  not who is connected where. That needs a table of connections that is wrong
  after each crash.
- **An actor for each player**, found by hashing like a battle. Worth it once
  players hold state in memory. They do not.
- **Redis or NATS.** Built for this, but one more thing to run. `post.rs` is the
  only module that would change.
- **A table of messages that clients poll.** Slower, and it stores what players
  say.

## Consequences

- Every server receives every event, and Postgres sends notifications one commit
  at a time. That is the limit to watch as chat grows.
- An event must fit in a notification, below 8000 bytes. A message with 200
  hearers does.
- Each server holds one more connection to Postgres.
- A server that loses its connection misses the events sent meanwhile.
- The limit on messages is counted by each server for itself.
- There is no way to block or report a player yet. It has to come before the
  game opens to strangers.
