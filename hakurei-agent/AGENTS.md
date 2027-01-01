# hakurei-agent

A player without a person. It talks to the server as the game does, and a policy
decides what it does.

Read the `AGENTS.md` of the root first.

```sh
cargo run -p hakurei-agent -- run --battle <id>   # needs a server
cargo clippy -p hakurei-agent --all-targets
cargo test -p hakurei-agent
```

## Where things are

| Path | What |
| --- | --- |
| `src/policy.rs` | `DecidePolicy`, and the players `scripted` and `random` |
| `src/brain.rs` | the one that asks a language model |
| `src/agent.rs` | plays until the duel is over |
| `src/gateway.rs` | lets another program play, over stdin and stdout |
| `src/client.rs` | what it asks of the server |

## Careful

- It sees only what a player sees. Never let it use `hakurei-server` or
  `hakurei-core` outside of tests.
- Standard output belongs to the gateway. Say everything else on standard error.
- No key of a model in the code or a test. It comes from
  `HAKUREI_AGENT_API_KEY`.
- It starts duels only on a server with `HAKUREI_SCENARIO`, because it does not
  walk.
