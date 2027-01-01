# hakurei-proto

The contract between the server and everybody who talks to it. The types in Rust
are made from it when it is built.

Read the `AGENTS.md` of the root first, and
[the skill `change-the-wire`](../.agents/skills/change-the-wire/SKILL.md).

```sh
cargo test -p hakurei-proto
```

## Careful

- The only file to edit is `proto/world/world.proto`. `docs/api.md` explains it.
- Only add. Never renumber or reuse a field or a value.
- The values of `enum Feature` follow each other without a gap, or the later ones
  are not seen.
- Each new `Feature` needs a flag in `manifests/base/flags.json`.
