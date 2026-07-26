# ADR-004: Persistence via Postgres (sqlx)

Status: Accepted

Date: 2026-07-20

## Context

Actor state is hot data in memory; it needs a durable checkpoint store.

## Decision

Use Postgres via sqlx as the checkpoint store for Kameo actor state. Checkpoint
cadence is TBD.

## Consequences

- Postgres is a hard dependency (deferred to post-greyboxing).
- Greyboxing note: do not pull sqlx until the sim seam is proven in-process. The
  world currently resets on restart; snapshot or append the command log to
  Postgres later — `step` does not change.
