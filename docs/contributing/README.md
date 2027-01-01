# Make a change

From an idea to a merged pull request. It is the same for people and for agents:
agents have it as [skills](../../AGENTS.md#skills), too.

## Before you begin

- [Set up your computer](../develop.md#set-up-your-computer)
- For anything that takes more than a few hours, an [issue](issues.md), so that
  nobody else does it at the same time

## Find what to edit

| To change                                  | Edit                         | Then read                              |
| ------------------------------------------ | ---------------------------- | -------------------------------------- |
| a rule of a duel, a card, a boss           | `hakurei-core/src/world`     | [Game design document](../design/gdd.md) |
| a person, a duel, a place, a chapter       | `packs`                      | [Content packs](../content-packs.md)   |
| what the server offers or saves            | `hakurei-server`             | [Architecture](../design/architecture.md) |
| a call between client and server           | `hakurei-proto/proto`        | [API](../api.md)                       |
| what is on the screen                      | `hakurei-app`                | [Art direction](../design/art-direction.md) |
| how servers work together                  | `hakurei-gameserver`         | [its README](../../hakurei-gameserver/README.md) |
| these pages                                | `docs`                       | [Write documentation](documentation.md) |

Each of these folders has an `AGENTS.md`, with what to copy and what to be careful
with. It helps people as well.

## Steps

1. Make a branch from `main`.

2. Change the code. New behaviour gets a test, and a feature gets a
   [flag](../feature-flags.md).

3. Change the pages that say how it was, in the same pull request.

4. Check the crates that you changed, and the pages:

   ```sh
   cargo clippy -p hakurei-core --all-targets
   cargo test -p hakurei-core
   cargo test -p hakurei-docs
   nix fmt
   ```

5. Commit with `git commit --signoff`, and sign the commit.

6. Open a pull request. Say why, what, how you checked it, and link the issue.

## Commits

- The title is plain text with a capital letter: "Keep a duel when its server
  stops". It has no prefix such as `feat:`.
- The body says why. What changed can be seen.
- `Signed-off-by` says that you may give this work under its licence.

## Pull requests

- One subject each. What you repair on the way gets its own.
- For what can be seen, add a picture.
- Say so when the server and the game have to go out together.
- Don't add work to somebody else's pull request without asking.

## Merge

`main` needs an approving review, signed commits and a straight history, so pull
requests are squashed or rebased. A person decides to merge. An agent merges only
when a person asked for that pull request.

Pull requests of bots are decided when they are reviewed: merge, repair or close
them. A bot doesn't read comments.

## What's next

- [Checks](ci.md): what runs on your pull request
- [Issues](issues.md): what to do next
