# hakurei-app

The game on the screen, made with gpui. It shows what the server says, and sends
what the player wants.

Read the `AGENTS.md` of the root first, and
[the skill `change-the-screen`](../.agents/skills/change-the-screen/SKILL.md).

```sh
cargo run -p hakurei-app          # with a server on 127.0.0.1:50051
cargo clippy -p hakurei-app --all-targets
cargo test -p hakurei-app         # GitHub does not run these
```

## Copy from

| To make | Copy |
| --- | --- |
| a window that shows something | `src/newspaper.rs` |
| a window to act in | `src/market.rs` |
| something at a place of the land | `src/errands.rs`, and its use in `src/zone_map.rs` |

## Where things are

| Path | What |
| --- | --- |
| `src/shell.rs` | the screens, the keys, and who hears what |
| `src/windows.rs` | the windows, the bar, and the help |
| `src/battle_view.rs` | a duel |
| `src/zone_map.rs`, `src/zone_art.rs` | walking, and how the land looks |
| `src/theme.rs` | colours, type, buttons, paper |
| `src/net.rs`, `src/world_link.rs`, `src/social_link.rs` | what is asked of the server |
| `assets/content` | pictures and fonts, which are files beside the program |
| `art` | the scripts that draw them |

The whole list is at the top of `src/main.rs`.

## Careful

- No rule of the game is here. It uses `hakurei-core` only to show what a card
  would do.
- Never wait in the thread that draws.
- The window stays black without a window manager.
- Pictures are made by `art`, not by hand. Change the script, and run it.
- gpui has no shaders. Blurred and lit pictures are made once, and kept.
