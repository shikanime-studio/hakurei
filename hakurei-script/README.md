# hakurei-script

For who writes the script of a content pack. A script is a function from a `Turn` to an
`Answer`: the server asks it what its character does, as their turn begins. It is built
to WebAssembly.

## Run and test it

```sh
cargo test -p hakurei-script
```

## Learn more

- [Content packs](../docs/content-packs.md): how to write and ship one
- [hakurei-script-host](../hakurei-script-host/README.md): what runs it
