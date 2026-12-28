# ADR-0016: Feature flags

Status: Proposed

Date: 2026-12-28

## Context

When a feature misbehaves, the only remedy is a new build, and until it is out the
feature goes on doing harm. Whoever runs the game needs to switch one off within a
minute, and to try a new one with a few players first.

## Decision

**Every feature has a flag, read through OpenFeature.** `Feature` in `world.proto`
lists them, and `hakurei-gameserver` holds the generic part.

**The server evaluates the flags itself.** It reads flagd's format from a file, or
follows a flagd's sync stream. A request never waits for another service, and a
flag server that is down changes nothing.

**The server enforces, the client follows.** The server refuses what is off. The
client asks `GetFeatures` every 10 seconds and hides it. A modified or old client
gains nothing.

**Off stops what is new.** Reading, leaving and cancelling stay open, running duels
finish, and nobody loses anything. An open trade freezes, because closing it is
the part of trading most likely to be the reason for the switch.

**On is the default.** Without any setup, and for a flag that nobody defined, the
feature is on. But a server whose source is set and cannot be read does not start.

## Alternatives

- **Environment variables.** They need a restart, and know no single players.
- **A table in Postgres and our own admin tool.** It means building targeting,
  history and access rules, which a file in Git and OpenFeature already have.
- **Asking a flagd for each evaluation (`rpc`).** It adds a network call to every
  request, and needs an answer for when it fails.
- **Running a flagd in the cluster now.** With one file and few servers it brings
  only one more thing to run. The server can already follow one, so this can
  change without a new build.
- **Pushing changes to clients through `Listen`.** That stream needs Postgres and
  belongs to one player, while flags can differ between players at any time.
  Ten seconds are soon enough, because the server refuses at once.

## Consequences

- A new feature is not finished without its flag. A test compares the list with
  `manifests/base/flags.json`.
- Two builds of Tonic and Prost are linked, because the flagd provider uses newer
  ones than we do. That ends when we upgrade.
- Servers can disagree for the minute in which Kubernetes brings them a new file.
- Rules inside a duel have no flags: duels that run would change under the players.
- The flags of a public repository are public. Targeting by subject belongs into a
  private source.
