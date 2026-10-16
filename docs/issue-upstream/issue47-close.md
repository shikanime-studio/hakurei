Closing comment for the epic — every acceptance criterion is now satisfied by
shipped, merged work.

- [x] `cargo test -p hakurei-agent` green with no server (graceful-skip, PR #46
      discipline)
  - 9 brain unit tests + full agent suite run with no server and no network;
    green.
- [x] `cargo test -p hakurei-agent` green with a server up
  - `agent_drives_world_forward` e2e passes against a live `hakurei-server`.
- [x] Campaign runs all 3 scenarios and emits JSON+MD reports with
      `FIND n PASS|BUG` lines and win-rate stats
  - Shipped as the `hakurei-playtest` crate (#52 refactor):
    `campaign --scenarios skirmish,misty_lake,scarlet_devil_mansion` writes
    `campaign.json`/`campaign.md`, includes `wins_by_faction`, `resolved`,
    `avg_action_rate`, and renders `FIND n PASS|BUG` findings (mob-passivity,
    no-win-path, rejection-storm). The original `scripts/playtest-agent.sh`
    shape was superseded by the native binary during the #52 reframe
    ("everything should be in Rust").
  - Evidence of a real campaign on main after #57: resolved 3/3 under both
    scripted and random brains, no BUG findings.
- [x] No secrets embedded; LLM key via env only
  - PR #58: `AgentPolicy` reads `HAKUREI_AGENT_API_KEY` / `HAKUREI_AGENT_MODEL`
    / `HAKUREI_AGENT_BASE_URL`; HTTP failures report status only. Requesting
    `--brain llm` without a key is a hard config error so fallback can't mask
    it.

Additional work landed under this epic's umbrella:

- #55: fixed the subscribe bridge staleness + driver turn-conclusion that froze
  battles.
- #57: fixed the snapshot-rebuild active-entity clobber that made the server AI
  pass every turn (found via this epic's adversarial playtest harness).

Closing as complete.
