# hakurei-playtest

Plays many matches with [hakurei-agent](../hakurei-agent/README.md) against a server of
its own, writes down what happened, and points out what looks wrong.

## Run and test it

```sh
cargo build -p hakurei-server      # it starts this one
cargo run -p hakurei-playtest -- campaign
cargo test -p hakurei-playtest
```

It says where it wrote the results.

> **Caution:** On Windows it first stops every `hakurei-server.exe` that runs.

## Learn more

- [Develop Hakurei](../docs/develop.md): run the server and the bots
- [Issues](../docs/contributing/issues.md): what to do with what it finds
