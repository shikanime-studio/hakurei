# ADR-005: Transport crates (Bevy + Tonic)

Status: Superseded by ADR-0008 (2026-11-30) — the app crate moves to gpui; the
Tonic server side is unchanged.

Date: 2026-07-20

## Context

The Greyboxing boundary is normally "no transport", but the user explicitly
crossed it (human request) to validate the sim seam over the wire.

## Decision

Add transport crates: `hakurei-app` = Bevy (bin), `hakurei-server` = Tokio +
Tonic. Both are currently stubs. The gRPC proto is deferred until the sim
Command/Event types (#2) are defined — transport speaks those types, not
invented ones.

## Consequences

- Transport exists only to exercise the sim seam; fake clients/servers are fine
  for now.
- The proto must not introduce types that diverge from the eventual sim
  Command/Event vocabulary.
