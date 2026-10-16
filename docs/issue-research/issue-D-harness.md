## Symptom

The `hakurei-playtest` networked harness trips a **rejection-storm** on wide
maps (`misty_lake`, `scarlet_devil_mansion`): the scripted agent issues commands
faster than the 600 ms-paced server AI processes them, so stale commands are
rejected and the match stalls. `skirmish` (small map) resolves; the other two do
not under the `scripted` brain.

## Root cause (already diagnosed)

Harness infra, **not** a sim defect. Proven by `scenario_convergence.rs` and
`population_playtest.rs`, which drive the exact same `step`/`ai::decide` seam
in-process and resolve all 3 scenarios cleanly. Contributing factors:

- Agent fires ahead of the AI driver's per-turn sleep (`HAKUREI_AI_PACE_MS`).
- No workspace pre-provisioning / dedicated ports for concurrent scenario
  servers (A2A port collision was fixed in the campaign harness, but the timing
  race on wide maps remains).

## Why fix

The networked harness is the only path that exercises the _real_ gRPC client +
AI-driver loop end-to-end. Until it is trustworthy, automated critic re-runs
(from the `critic-playtest-loop` workflow) cannot run unattended.

## Proposed approach

1. Pre-create per-scenario workspaces / dedicated ports before spawning servers.
2. Pace the agent to the server AI cadence (or drive the agent decision loop off
   the `Watch` turn-advance signal rather than a fixed timer).
3. Add a harness self-check: if rejection rate exceeds a threshold on a map the
   in-process test resolves, fail loudly (harness bug, not sim bug).

## References

- `hakurei-playtest/src/campaign.rs` (per-scenario A2A port + pace env already
  set for the random brain)
- `hakurei-server/src/ai.rs` (`HAKUREI_AI_PACE_MS`)
- `hakurei-core/tests/scenario_convergence.rs`, `population_playtest.rs`
  (in-process proof the sim is fine)

## Acceptance

`hakurei-playtest campaign --policy scripted` resolves all 3 scenarios with
rejection rate comparable to the in-process runs (< ~5%). No change to
`hakurei-core` sim logic.
