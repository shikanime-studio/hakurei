# ADR-0011: Ownership of battles across servers

Status: Accepted

Date: 2026-12-27

## Context

ADR-001 asks for exactly one owner for each battle, on any number of servers, so
that adding a server adds capacity. ADR-003 keeps Kameo inside a server and
decides ownership in Postgres. Issue #275 asks how a server becomes the owner,
how a battle moves, how a request finds it, and what a crash does.

## Decision

**Membership.** Every server renews a row in the `node` table each second. A row
older than 5 seconds belongs to a dead server.

**Ownership.** Each server reads the live rows and computes the owner of a
battle id with rendezvous hashing. All servers compute the same answer without a
coordinator, and a server that joins or leaves moves only its own share.

**Enforcement.** The lists can differ for a moment, so the hash only says where
a battle should run. The battle's row decides who may write. Loading a battle
raises its `revision` and stores a new `claim`. A save names the revision it
read, so the previous owner cannot save any more. Every second each server also
drops the battles whose claim was replaced, so it does not go on showing an old
copy.

**Routing.** A client may connect to any server. That server passes the
unchanged gRPC request to the owner, with the player's own token, and the owner
checks the token itself. A forwarded request is answered where it lands and
never forwarded again. When a battle moves, the server that holds the client's
`Subscribe` stream continues it from the new owner.

**Joining, stopping, crashing.**

- A server that joins is used from the next second on.
- A server that receives SIGTERM leaves the list first, keeps answering for two
  seconds while the others take over, and then stops.
- After a crash the others take over within about 6 seconds. No answered command
  is lost, because it was saved before it was answered.
- A frozen server that wakes up cannot save the battles that others took over.
- A server that cannot reach Postgres for 5 seconds stops answering for battles.

**Players and zones.** Each player's zone, level and XP is one row, changed in
one statement or transaction. Postgres is their owner, and they need no actor.
This can change when a zone holds state that is too busy for that.

## Alternatives

- **A fixed number of shards with one lease each.** The usual design, and the
  first proposal here. Claims on the battle row already give each battle one
  writer, so shards would add a table and a handover protocol without adding
  safety.
- **Kameo remote actors.** Rejected in ADR-003.
- **Redirecting the client to the owner.** Every client would need to reach
  every server, and to follow moves.

## Consequences

- The deployment can change its replica count at any time. Servers need
  `DATABASE_URL` and `HAKUREI_NODE_URL`.
- All servers write to one Postgres, which is the next limit.
- A request that reaches the wrong server costs one more hop.
- Tokens travel between servers in plain HTTP. Keep that network private, or
  encrypt it with a service mesh.
- Two versions of the server run side by side during an update, and a battle can
  move to either. A change to the saved battle has to be readable by both.
