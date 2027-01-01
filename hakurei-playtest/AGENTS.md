# hakurei-playtest

Lets agents play duels on servers that it starts itself, and writes down how they
went.

Read the `AGENTS.md` of the root and of `hakurei-agent` first.

```sh
cargo build -p hakurei-server                      # it starts this one
cargo run -p hakurei-playtest -- campaign
cargo test -p hakurei-playtest
```

## Where things are

| Path | What |
| --- | --- |
| `src/campaign.rs` | starts a server for each duel, and sums up |
| `src/runner.rs` | one match |
| `src/critique.rs` | what is wrong with it: `FIND n PASS` or `BUG` |

## Careful

- It does not judge the balance. `hakurei-core/tests/leveled_balance.rs` does, much
  faster: the skill `change-rules`.
- Give `--out` a whole path. Otherwise the report goes into a folder beside the
  program that was built.
