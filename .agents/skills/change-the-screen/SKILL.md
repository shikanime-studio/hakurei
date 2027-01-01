---
name: change-the-screen
description:
  Use to add or change what the game shows, such as a window, a button, a key, a
  colour or a picture, and to take a screenshot of it.
---

# Change the screen

1. Read `docs/design/art-direction.md`: the rules, and "Interface" or "World map".
2. Find the module, in the list at the top of `hakurei-app/src/main.rs`. Copy one
   that is alike: `hakurei-app/src/newspaper.rs` is a window that only shows
   something, and `hakurei-app/src/market.rs` one to act in.
3. Take colours, buttons, paper and keys from `hakurei-app/src/theme.rs`. Never
   write a colour into another file.
4. For a new window, follow the top of `hakurei-app/src/windows.rs`, and give it a
   key that nobody has.
5. Say it in the help: `STEPS_TO_PLAY` in `windows.rs`, or `HELP` in `chat.rs`, and
   in `docs/guide/reference.md`.
6. Test what it says and when it can be pressed, without a window. See `mod tests`
   in `hakurei-app/src/errands.rs`.
7. Look at it, with a mouse and with the keyboard alone.

## Look at it without a screen

Packages and commands are in "Run the game without a screen" of
`docs/develop.md`. The window is black without a window manager. Start one client
at a time, and delete no picture of somebody else.

To see two players, sign in with `hakurei-agent`, or write an example for
`hakurei-server/examples` and do not commit it.

## Rules

- **Nothing waits for the network in the thread that draws.** Ask through a
  channel. The threads are in "Desktop client" of `docs/design/architecture.md`.
- **The server is right.** Show what it answered, not what was asked for.
- **One red button for each screen**: the main action. Gold is for now.
- **Colour is never the only sign.** Add a shape, a pattern or a word.
- **Everything works with the keyboard**, and the key stands beside the button.
- **A key does nothing behind an open window**, and nothing while somebody types.
- **A switched-off feature is hidden**: `self.has(Feature::…)`.
- **Say why a button does not work**, where the button is.
- **Names are chosen ones**, never a subject.
- **Pictures and fonts are our own, or free.** Write where one is from in
  `docs/design/asset-sources.md` before you add it.
