# hakurei-app

The game that players see, made with gpui, for Windows, macOS and Linux. It shows what
the server says, and sends what the player wants. It decides nothing.

On Linux, building it needs the packages that are listed in
[Develop Hakurei](../docs/develop.md#set-up-your-computer).

## Run and test it

```sh
cargo run -p hakurei-app
cargo test -p hakurei-app
```

## Learn more

- [Get started](../docs/guide/get-started.md): play it
- [Art direction](../docs/design/art-direction.md): how it should look
- [Isometric view](../docs/design/isometric-view.md): from a cell to the screen
