# ADR-004: Persistence via Postgres (sqlx)

Status: Accepted

Date: 2026-07-20

## Context

Actor state is hot data in memory; it needs a durable checkpoint store.

## Decision

Use Postgres via sqlx as the checkpoint store for Kameo actor state. A battle is
saved after every accepted command, before the caller gets an answer.

## Consequences

- Each battle is one row that holds its complete state (ADR-0010).
- Postgres is optional in development. Without `DATABASE_URL` nothing outlives
  the process.
- If `DATABASE_URL` is set and the database is unreachable, the server does not
  start, because running from memory would lose progress.
