# hakurei-launcher

What players install. It signs them in, downloads the game, keeps the game and itself up
to date, and starts the game. The feature `window` shows it in a window. Without it, it
talks in the terminal.

The installers for Windows, macOS and Linux are in `installer`.

## Run and test it

```sh
cargo test -p hakurei-launcher
```

## Learn more

- [Develop Hakurei](../docs/develop.md#run-the-launcher): run it with a release of your own
- [hakurei-downloads](../hakurei-downloads/README.md): the other side
- [ADR-0018](../docs/adr/0018-downloads.md): why it works like this
