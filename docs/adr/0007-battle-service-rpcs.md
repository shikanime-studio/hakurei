# ADR-0007: State-oriented BattleService RPCs replace the Watch event stream

Status: Accepted

Date: 2026-08-22

## Context

The current contract (`world.proto`) streams snapshot + event deltas over a
single `Watch` server-stream and returns events from `Apply`. This couples every
client to sim semantics:

- The client folds `Event` oneof arms into local state (`drain_updates`),
  duplicating server-side logic in Bevy systems.
- Tick-gap resync (#17) exists only because deltas can drop.
- Two channels carry the same data: `ApplyResponse.events` and the Watch stream
  rebroadcast.
- Every feature touches three places: proto `oneof` arm + server emit + client
  fold arm.

## Decision

Replace the event-driven wire contract with state-oriented RPCs:

```proto
service BattleService {
  rpc GetState(...)      returns (World);
  rpc Move(...)          returns (MoveResult);
  rpc CastSpellcard(...) returns (CastResult);
  rpc EndTurn(...)       returns (EndTurnResult);
  rpc Subscribe(...)     returns (stream World);  // full snapshot on change
}
```

Clients stop folding events; they replace their projection with the latest
`World` snapshot and compare ticks for resync. `LobbyService` (#20) is
unchanged. `Keepalive` folds into `GetState`.

The internal event system stays. ADR-003 is untouched: the kameo actor keeps its
broadcast channel, and `world_impl.rs` folds broadcast `(tick, Event)` tuples
into updated snapshots behind the RPC facade. Events become an implementation
detail of the actor, not a wire type.

## Alternatives considered

- Keep deltas, fix the client fold: preserves bandwidth but keeps the
  three-place change tax and resync machinery forever.
- Bidirectional command stream: single connection, but reconnect/resume
  semantics are harder than re-subscribe, and it still ships deltas.

## Consequences

- Wire contract shrinks; adding a verb is one additive RPC instead of a
  proto+server+client triple edit.
- Bandwidth trades bytes for simplicity: full snapshots per change are trivial
  at skirmish scale (~6 entities). Revisit at zone scale — that is ADR-001
  sharding territory, not this ADR's problem.
- The client deletes its event-fold state machine; correctness moves to "render
  latest snapshot", which is easier to test.
- Migration lands as one PR (#29) because proto, server facade and client
  consumer must flip together.
