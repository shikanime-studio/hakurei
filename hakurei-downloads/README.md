# hakurei-downloads

The download server. It serves one release from a folder: the launcher to everybody, and
the game to who signed in.

## Run and test it

```sh
cargo run -p hakurei-downloads -- --help
cargo test -p hakurei-downloads
```

## Learn more

- [Settings](../docs/settings.md): its flags
- [Develop Hakurei](../docs/develop.md#run-the-launcher): make a release to try
- [hakurei-launcher](../hakurei-launcher/README.md): the other side
