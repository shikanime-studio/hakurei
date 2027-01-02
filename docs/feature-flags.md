# Feature Flags

Every feature of the game has a switch. Whoever runs the game can turn one off
and on again without a new build and without a restart, for everybody or for some
players. The server decides; the client hides what is off and says so in the chat.

## Switch a feature off

The server reads the flags from a file in the format of
[flagd](https://flagd.dev/reference/flag-definitions/). In this repository that is
`manifests/base/flags.json`, with every feature on. To switch trading off, change
its `defaultVariant`:

```json
"trading": {
  "state": "ENABLED",
  "variants": { "on": true, "off": false },
  "defaultVariant": "off"
}
```

Leave `state` alone. `DISABLED` means "ignore this flag", so the feature stays
**on**.

Try it locally with a copy of the file, and edit the copy while the server runs:

```sh
cp manifests/base/flags.json /tmp/flags.json
FLAGD_OFFLINE_FLAG_SOURCE_PATH=/tmp/flags.json \
  cargo run -p hakurei-server -- --addr 127.0.0.1:50051
```

On Kubernetes the file is the ConfigMap `hakurei-flags`. Commit the change and let
it deploy. In an emergency, `kubectl edit configmap hakurei-flags` works too, until
the next deployment writes the file again. Kubernetes takes about a minute to
bring a change to the pods.

The server follows the file at once. Clients ask every 10 seconds.

## Switch it off for some players

A flag can have `targeting`, which wins over `defaultVariant`. The targeting key is
the subject that a player signs in with.

Only one player has the feature:

```json
"targeting": {
  "if": [{ "==": [{ "var": "targetingKey" }, "their-subject"] }, "on", "off"]
}
```

One player in ten has it, and always the same ones:

```json
"targeting": { "fractional": [["on", 10], ["off", 90]] }
```

This file can be public. Do not put the subjects of real players into this
repository.

## The features

Off always means that nothing new begins. What players own is kept, reading stays
possible, and so do the ways out: declining, leaving, cancelling, removing.

| Flag             | While it is off                                                    |
| ---------------- | ------------------------------------------------------------------ |
| `chat`           | Nobody can say or whisper anything                                 |
| `renaming`       | Names stay as they are                                             |
| `groups`         | No invitations and no joining. Groups stay, and can be left        |
| `shared-duels`   | Nobody joins another's duel, and duels do not wait for the group   |
| `friends`        | No new friendships. Friends can be removed                         |
| `blocking` | Nobody can block anybody else. Blocks stay, and can be taken back |
| `reports` | Nobody can report a player |
| `guilds`         | No founding, joining, ranks or removals. Members can leave         |
| `trading`        | No new trades. An open one freezes, and can only be cancelled      |
| `materials`      | Won duels bring no materials and no offerings                      |
| `market` | Nobody sells or buys. Lots stay, and can be taken back |
| `crafting`       | Nobody makes things or brings one to a new duel. Bags keep them    |
| `newspaper` | Nobody reads the newspaper. Its events are noted meanwhile |
| `donations` | The donation box takes nothing |
| `faction-contests` | No sides, no faith, and no festivals. Sides are kept |
| `errands` | Nobody asks for anything, and messages wait. They still end at midnight |
| `shared-incidents` | No incidents and no feasts. Who wins duels meanwhile is not noted as a helper |
| `ranked-duels` | Nobody looks for a ranked duel or reads the ranking. Ratings are kept, and running duels count |
| `sparring` | Nobody asks another player for a duel, or accepts one |
| `story`          | The story waits. Its places have their usual duels                 |
| `duels`          | No new duels, no practice. Running ones go on to their end         |
| `walking`        | Everybody stays where they are                                     |
| `nearby-players` | Players do not see each other on the map                           |
| `experience`     | Duels bring no XP                                                  |
| `spell-points`   | Saved points have no effect in new duels, and come back later      |
| `boss-counters`  | Bosses in new duels do not answer heavy damage with a card         |
| `boss-scripts`   | Opponents in new duels follow no script of their content pack       |
| `content-packs`  | No new duels or story steps from [content packs](content-packs.md), so the story waits |
| `enemy-easing`   | Enemies in new duels do not get weaker after losses                |

`experience` and `materials` count when a duel ends, not when it begins.

The rules inside a duel, such as declared spell cards, have no switch. Changing
them is a change of balance, and duels that run would break.

## See what the flags do

The server reports each evaluation through OpenTelemetry, so a trace shows which
flag refused a request. See [observability.md](design/observability.md).

## Where the flags come from

| Variable                         | Effect                                        |
| -------------------------------- | --------------------------------------------- |
| `FLAGD_OFFLINE_FLAG_SOURCE_PATH` | Read this file, and follow it                 |
| `FLAGD_RESOLVER=in-process`      | Follow a flagd, or anything that speaks its sync protocol |
| `FLAGD_HOST`, `FLAGD_SYNC_PORT`  | Where that flagd is; `localhost:8015` if unset |

Give every server the same source.

Next to a Kubernetes Service named `flagd`, Kubernetes sets `FLAGD_PORT` to an
address that is not a port, and flagd refuses to start. Set
`enableServiceLinks: false` on the pods of flagd and of the game.

- Without any of them, every feature is on.
- A server that cannot read its source does not start. Otherwise a feature that was
  switched off for a reason would come back.
- A file that breaks later, or a flagd that goes away, changes nothing: the last
  flags stay.
- A flag that is missing from the file, or that has no true or false value, is on.
  A misspelt name therefore does nothing. The server logs `flag is unusable` for a
  wrong value, but cannot know of a wrong name.

## Add a feature

1. Add a value to `enum Feature` in `world.proto`, with the next free number. Its
   flag has the same name: `FEATURE_SHARED_DUELS` is `shared-duels`.
2. Add the flag to `manifests/base/flags.json`, on. A test fails until you do.
3. In the server, call `self.features.require(Feature::…, &subject)` before
   anything new begins. Leave reading and the ways out open.
4. In the client, hide it behind `self.has(Feature::…)`.
5. Add it to the table above, and test in `hakurei-server/tests/features.rs` what
   happens to things in progress.
