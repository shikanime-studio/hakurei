# ADR-003: Authoritative server as Kameo actor cluster

Status: Accepted

Date: 2026-07-20

## Context

ADR-001 mandates one authoritative sim. It must be distributable and
fault-tolerant without reimplementing that machinery.

## Decision

Implement the authoritative sim as Kameo actors; the cluster provides
distribution and fault tolerance. Clients remain thin command issuers. Keep the
core `step` function pure and actor-independent (the actor only owns the held
`World` and calls `step`).

## Consequences

- Kameo is a hard dependency for the server.
- Greyboxing note: do not pull Kameo until the sim seam (ADR-002 invariant) is
  proven in-process. `hakurei-core` owns the actor; `hakurei-server` holds an
  `ActorRef` and calls `ask(Apply)` / `ask(Snapshot)`.
