## Context

Second implementation slice of #45 (after #59 wires the JSON-RPC surface). Once
external peers can drive entities, they need visibility into battle progress.
This slice exposes the event stream to A2A peers.

## Design

- The `WorldActor` broadcast channel is already the single fan-out point for
  both the gRPC Subscribe bridge and the AI driver. Add an A2A-facing
  projection:
  - `tasks/sendSubscribe`-style polling method returning events since a cursor
    (tick), or SSE at `GET /events` streaming the same broadcast.
  - v1 preference: **cursor polling** (`GET /tasks/<id>/events?since=<tick>`) —
    stateless, no long-lived connection handling in axum, trivially testable;
    matches how the playtest harness already consumes snapshots.
- Events are projected to the same JSON shape as the gRPC stream (no internal
  kameo types leak across the boundary).
- Auth: same peer-token gate as #59; an unauthenticated caller gets only the
  Agent Card.

## Acceptance criteria

- [ ] An authenticated A2A peer can observe battle events (cursor-poll endpoint
      returning projected events since `<tick>`).
- [ ] Event payload shape matches the gRPC Subscribe projection (documented
      mapping).
- [ ] Unauthenticated callers cannot read events.
- [ ] Live e2e: drive an entity via SendMessage, observe the resulting
      TurnStarted/Damage/Moved events via the poll endpoint.
