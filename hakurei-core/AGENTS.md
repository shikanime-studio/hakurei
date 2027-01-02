# hakurei-core

The rules of a duel, and of levels and experience. It is a pure library: no clock,
no chance, no network, no storage.

Read the `AGENTS.md` of the root first, and
[the skill `change-rules`](../.agents/skills/change-rules/SKILL.md).

```sh
cargo clippy -p hakurei-core --all-targets
cargo test -p hakurei-core
```

## Where things are

| Path | What |
| --- | --- |
| `src/world/sim.rs` | `step`, which is every rule |
| `src/world/types.rs` | `World`, `Entity`, `Command`, `Event` |
| `src/world/grid.rs` | cells, range, areas, ways |
| `src/world/character.rs` | cards, points, who is on whose side |
| `src/world/ai.rs` | what the computer does: `decide` |
| `src/world/script.rs` | what a script of a pack sees and answers |
| `src/progression.rs` | experience, levels, spell points |
| `tests/declared_cards.rs` | how to test a rule. Copy from it |

## Careful

- Only `step` changes a `World`.
- `World` is saved as JSON. A new field needs `#[serde(default)]`.
- It may use `hakurei-content` in tests, and never otherwise.
- Iterate over `BTreeMap`, never over a `HashMap`: the order has to be the same on
  every server.
