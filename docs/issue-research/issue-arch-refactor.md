## Goal

Remove the A2A gateway (JSON-RPC peer protocol) from `hakurei-server` and
replace it with a cleaner agent architecture: agents attach to a **shared
headless game client**, not to the server directly.

## Why remove A2A

- It is a _second_ control surface beside gRPC serving the same actor — two
  protocols to auth, test, and keep consistent (ADR-0007 already defines the one
  true wire: BattleService RPCs).
- No current consumer: hakurei-agent drives entities over gRPC today; the A2A
  gateway has zero in-repo clients.
- The direction below supersedes "server speaks agent-protocol": agents become
  just another _client_ of the game, which is both simpler and more faithful (an
  agent that sees what a player sees).

## Target architecture

```text
                    ┌────────────────────┐
                    │  hakurei-server    │  authoritative sim + gRPC only
                    └─────────┬──────────┘
                              │ BattleService RPCs (ADR-0007)
              ┌───────────────┴────────────────┐
              │   hakurei-client (NEW shared)  │  headless game client:
              │ net/session · state projection │  everything a renderer needs,
              │ input/command queue · audio bus│  minus the pixels
              └───────┬──────────────┬─────────┘
                      │              │
        ┌─────────────▼───┐   ┌──────▼──────────────────┐
        │ hakurei-desktop │   │ hakurei-agent           │
        │ winit+Bevy      │   │ brains behind one seam: │
        │ render/audio/UI │   │ scripted · rules · LLM  │
        │                 │   │ vision-LLM (reads the   │
        │                 │   │ rendered frame) · A2A   │
        │                 │   │ gateway for EXTERNAL    │
        │                 │   │ agents (moved here)     │
        └─────────────────┘   └─────────────────────────┘
```

- **hakurei-client** (name TBD): extracted from today's `hakurei-app` —
  session/auth, state projection, input queue, camera math, audio event bus —
  compiled headless (no window, no GPU). Desktop adds rendering; agent adds a
  brain. Both see identical game state.
- **Vision path:** desktop/client exposes frame capture; a vision-LLM brain
  consumes screenshots like a human player would — no privileged API access.
- **Agent interaction matrix (one crate, pluggable):** rule-based (current),
  scripted, LLM text, vision-LLM, heuristic; plus an optional A2A/agent-gateway
  endpoint hosted by hakurei-agent so _external_ agent processes can play too.
- **Server impact:** delete `a2a.rs`, its bootstrap spawn, and env plumbing;
  gRPC becomes the sole server surface.

## Slices (each independently mergeable)

1. **Remove A2A from server** (`a2a.rs`, bootstrap wiring, campaign env) +
   docs/ADRs updated. No behavior loss — no consumers exist.
2. **Extract hakurei-client** from hakurei-app (expand-contract; app keeps
   working at every commit).
3. **Re-seat hakurei-agent on the shared client** (replaces its private vendored
   proto path with the real client seam).
4. **Frame-capture seam + vision-LLM brain** (behind feature flag; optional
   dep).
5. **External-agent gateway in hakurei-agent** (the old A2A idea, re-homed at
   the right layer).

## Acceptance

A2A gone from server (grep-clean); desktop plays as before; agent drives battles
through the shared client; one integration test runs a headless client +
rule-based brain to victory.
