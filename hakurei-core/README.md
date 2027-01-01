# hakurei-core

The rules of a duel, as one pure function: `world::step(state, command)` gives the
next state. The same commands always lead to the same duel. It also holds levels and
the kits of the first characters.

It knows no network, no database and no clock, so that the server, the tests and the
bots all play by the same rules.

| Module | What |
| --- | --- |
| `world` | the duel: turns, cards, zones, the AI of enemies |
| `progression` | experience and levels |

## Run and test it

```sh
cargo test -p hakurei-core
cargo test -p hakurei-core --test live_pacing -- --nocapture   # how hard each duel is
```

## Learn more

- [Game design document](../docs/design/gdd.md): the rules in words
- [Data model](../docs/design/data-model.md): the types
- [ADR-0013](../docs/adr/0013-pure-battle-core.md): why it is pure
