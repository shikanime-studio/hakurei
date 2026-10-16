## Context

# 45 (A2A gateway) is a design/tracking issue: "Implementation to follow as

separate issues." This issue is the first implementation slice: expose the
authoritative world over the A2A JSON-RPC surface, brokered by hakurei-server.

## Design (grounded in the current stack)

- The server is tonic/gRPC-only today; there is no HTTP surface. Add `axum` on a
  separate port sharing the same `ActorRef<WorldActor>` + `OwnershipRegistry`
  handle as the gRPC service — one source of truth, one event stream.
- Protocol shape follows the deployed fleet convention (see shikanime A2A
  skill):
  - Agent Card at `GET /.well-known/agent.json` (name, url, capabilities).
  - JSON-RPC 2.0 at `POST /` with method `SendMessage`.
- Auth reuses the existing ownership model instead of inventing a parallel one:
  - Static peer tokens via env
    (`HAKUREI_A2A_PEER_TOKENS="name:tok,name2:tok2"`), constant-time compared
    (`subtle`/`hmac`), resolving to a peer name.
  - A matched peer maps to `Owner::Subject("a2a:<peer-name>")` — the SAME gate
    gRPC sessions pass through (`owner_of` / `is_owned_by`). No new authority
    model; an A2A peer is just another subject.
- Entity binding: `SelectCharacter`-style rebinding via the actor's existing
  `set_owner`. An A2A peer may only command entities bound to its own identity;
  AI-owned entities stay server-driven unless explicitly rebound to the peer.
- Event fan-out: reuse the actor's broadcast channel. v1 exposes polling
  (`tasks/get`) and snapshot pulls; streaming (SSE) deferred to keep slice 1
  thin.

## Acceptance criteria

- [ ] `GET /.well-known/agent.json` serves a valid Agent Card naming
      hakurei-server as the battle gateway.
- [ ] `POST /` accepts JSON-RPC `SendMessage`; an authenticated peer can drive
      an entity bound to its identity through the full Apply path
      (Move/Cast/EndTurn accepted by the sim).
- [ ] Peer tokens are env-configured and constant-time compared; wrong/absent
      token → JSON-RPC error (auth), never a panic.
- [ ] Ownership gate applies uniformly: a peer cannot command entities owned by
      other subjects or the AI driver.
- [ ] Unit tests green without a server; live e2e (agent card + SendMessage →
      world advances) green with one.
