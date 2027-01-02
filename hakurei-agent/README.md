# hakurei-agent

A player without a person. It talks to the server as the game does, and sees what a
player sees. A policy decides what it does: `scripted`, `random`, or a language model.
With its gateway, another program can play over standard input and output.

## Run and test it

```sh
cargo run -p hakurei-agent -- --help
cargo test -p hakurei-agent
```

## Learn more

- [Develop Hakurei](../docs/develop.md#let-an-agent-play): let it play a duel
- [Settings](../docs/settings.md): the model and its key
- [hakurei-playtest](../hakurei-playtest/README.md): many matches
