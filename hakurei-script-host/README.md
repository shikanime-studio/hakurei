# hakurei-script-host

Runs the scripts of content packs in a sandbox. A script gets the duel and answers.
It reaches no clock, no chance, no file and no network, and it is stopped after a
number of steps, so that every server gets the same answer. A script that fails has no
say in that turn, and the duel goes on.

## Run and test it

```sh
cargo test -p hakurei-script-host
```

## Learn more

- [Content packs](../docs/content-packs.md): how to write one
- [ADR-0020](../docs/adr/0020-content-packs.md): why WebAssembly
