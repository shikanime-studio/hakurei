# ADR-0009: Workspace layering for content, client and agent

Status: Accepted, recorded retroactively

Date: 2026-12-27 (decided earlier, in issues #52, #77 and #96)

## Context

The first ADRs describe three crates: core, server and app. The workspace now has
seven, and no ADR explains the split. The reasons are in the issues:

- Characters and scenarios were hardcoded in `hakurei-core`, so new content meant
  an engine change (#77).
- The server exposed a second control surface for agents (JSON-RPC, "A2A") beside
  gRPC. Both had to be secured and tested, and nothing in the repository used the
  second one (#96).
- An autonomous player should see what a human player sees, and it is not a test
  framework (#52).

## Decision

- `hakurei-content` holds game data and depends only on `hakurei-core`.
- `hakurei-client` holds the generated gRPC client, with no UI or GPU
  dependency.
- `hakurei-agent` is a normal client of the server, built on `hakurei-client`. It
  must not depend on the server or the core at run time.
- `hakurei-playtest` holds match running and critique, on top of the agent.
- The server speaks gRPC only. External agents attach to the agent's stdio
  gateway.

## Consequences

- The agent cannot use hidden server state, which keeps playtests honest.
- The proto file exists twice, in the server and in the client. Nothing checks
  that the copies match.
- The move of content out of core is unfinished. The four launch classes stay in
  core by choice, to keep historical parity. The scenario registry was also meant
  to move, but both crates now have one, and the server reads core's copy.
- The agent keeps its own command and faction types, which must follow the wire.
