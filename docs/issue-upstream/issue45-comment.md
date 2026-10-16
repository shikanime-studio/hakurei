Implementation breakdown filed:

- #59 — A2A gateway slice 1: axum JSON-RPC surface (Agent Card + `SendMessage`)
  over the authoritative actor, with peer-token auth mapped onto the existing
  `Owner::Subject` gate.
- #60 — A2A gateway slice 2: event fan-out to peers via cursor-poll endpoint
  projecting the same broadcast channel that feeds gRPC Subscribe.

Design notes grounding these in the current stack:

- The server is tonic/gRPC-only today; slice 1 introduces axum on a separate
  port sharing the same `ActorRef<WorldActor>` handle — one source of truth.
- No new authority model: an authenticated A2A peer becomes
  `Owner::Subject("a2a:<peer>")` and passes through the same ownership gate as
  gRPC sessions (`owner_of` / `is_owned_by`, issues #15/#20).
- Entity binding reuses the actor's existing `set_owner` rebinding path.
- Protocol shape follows the deployed shikanime A2A convention (JSON-RPC
  `SendMessage`, Agent Card at `/.well-known/agent.json`).
- Streaming deferred: v1 uses cursor polling, matching how the playtest harness
  already consumes state; SSE can layer on later without protocol changes.

# 43/#44/#49/#57 (driver liveness + turn advancement) were prerequisites for this

path — a frozen driver would equally freeze an A2A-driven entity. All landed.
