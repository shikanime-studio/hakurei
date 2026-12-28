# ADR-0015: The game server as an SDK

Status: Proposed

Date: 2026-12-28

## Context

`hakurei-server` mixed two things. One is hard and has nothing to do with
Touhou: one owner for each battle among many servers, saves that lock out an old
owner, streams that follow a battle, events that find a player on any server
(ADR-0003, ADR-0011, ADR-0014). The other is Hakurei: seats, turn limits, XP,
the story. Every new feature had to be read together with the first part, and the
first part could only be tested through battles.

## Decision

The crate `hakurei-gameserver` holds the first part. It depends on no other crate
of the workspace, so the compiler keeps the line.

**A game describes rooms.** A `Room` is one running instance, saved as one row. A
`Command` changes a copy of it or refuses. A `Game` holds what the rooms share
and answers two questions: what a change means outside its room (`settle`), and
when a room acts by itself (`timer`). These functions do not know about actors,
revisions or other servers.

**The SDK keeps the promises.** It saves before it answers, applies one command at
a time, gives each room one owner, and settles an effect in the transaction that
saves the room.

**The game keeps its services.** The SDK does not generate or wrap the gRPC
services. They call `Cluster::peer_for` and `Rooms::ask` themselves, so the wire
contract (ADR-0007) stays the game's own.

**The tables belong to the game.** The SDK ships their SQL, and each game copies it
into its migrations. The existing `battle` and `node` tables fit unchanged.

## Alternatives

- **A module in `hakurei-server`.** Less to set up, but nothing stops a rule from
  leaking in, and no other game can use it.
- **A separate service that games call over the network.** Then a command and its
  rules run in different processes, and saving a room together with a prize needs
  a protocol for what is one transaction today. A game could still offer rooms
  as a service by putting gRPC in front of this crate.
- **Agones or a similar fleet manager.** It starts a process for each match on
  Kubernetes. Here thousands of battles share a process and move between them, so
  it solves another problem.
- **Moving chat, groups and the shared world as well.** They change every week at
  the moment, and only one game uses them. They can follow once they are stable.

## Consequences

- Battle rules can be tested without actors, and the SDK without battles.
  `hakurei-gameserver/tests/nim.rs` is a second game that proves the line.
- A room has one timer, which is set again after every change.
- Reading who sits where no longer asks the actor. It reads the last saved state.
- The headers between client and server keep their `x-hakurei-` names, and the
  limits their `HAKUREI_` variables, which `hakurei-server` reads.
- The crate has no version of its own yet. Publishing it needs a decision on its
  license and on a stable interface.
