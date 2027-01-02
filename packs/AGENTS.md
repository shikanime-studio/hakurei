# Packs

Each folder is a content pack: people, duels, places and a chapter of the story, as
data. The game and the server read all of them when they start.

Read the `AGENTS.md` of the root first,
[the skill `add-content`](../.agents/skills/add-content/SKILL.md), and
`docs/content-packs.md`, which has the format.

```sh
cargo test -p hakurei-content                                # all packs are right
cargo test -p hakurei-core --test live_pacing -- --nocapture # and can be won
```

## Copy from

| To make | Copy |
| --- | --- |
| a whole pack, with everything in it | `packs/eientei` |
| a small one, with people of the game itself | `packs/mansion` |
| a script | `pack-scripts/eientei/night` |

## Careful

- Never rename a step that is on `main`, and never change a `class`.
- Nobody may cast all their cards in one turn: a hand costs more than `ap`.
- `scripts/*.wasm` is built by `pack-scripts/build.sh`. Commit it with its source.
- Every line and picture is our own.
