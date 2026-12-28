# ADR-003: Authoritative server as Kameo actors

Status: Accepted, amended 2026-12-27

Date: 2026-07-20

## Context

ADR-001 asks for one owner for each battle, player and zone, on any number of
nodes. The server must be distributable and fault-tolerant without writing its
own actor system.

The first version of this decision expected a Kameo cluster to provide the
distribution. Trials with Kameo 0.22.2 showed two gaps:

- Two processes could register the same global name, and lookups returned either
  one. Kameo therefore cannot decide who owns a battle.
- A burst of remote `tell` messages arrived out of order, and part of it had not
  arrived after five seconds, with no error reported.

## Decision

- Inside a node, run the authoritative state as Kameo actors. An actor owns its
  state and is the only one to change it.
- Between nodes, use gRPC calls that wait for a reply. Do not use Kameo remote
  actors.
- Decide ownership in Postgres (ADR-004), which every node already needs.
- Keep `step` pure and independent of actors. Clients remain thin command
  issuers.

## Consequences

- Kameo is a dependency of `hakurei-gameserver` only (ADR-0015). `hakurei-core` has no actors
  and no async runtime.
- Inside a node, Kameo's supervisors restart an actor that failed (ADR-0017).
- Moving state between nodes and recovering from a lost node are Hakurei's own
  code, not Kameo's.
- A node can forward the public gRPC requests, including `Subscribe` streams, to
  the owner unchanged.
