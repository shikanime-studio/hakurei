# Hakurei documentation

Everything about the game, sorted by what you want to do. Agents start with
[AGENTS.md](../AGENTS.md) instead.

## Play

- [Hakurei, the guide](guide/README.md): what you can do in Gensokyo
- [Get started](guide/get-started.md): to your first duel in a few minutes
- [Keys and commands](guide/reference.md)

## Build and change it

- [Develop Hakurei](develop.md): run it, test it, find your way in the code
- [Architecture](design/architecture.md): how the parts work together
- [Data model](design/data-model.md): types, tables, and what is on the wire
- [API](api.md): every call between client and server
- [Content packs](content-packs.md): add people, duels, places and chapters
- [Isometric view](design/isometric-view.md): from a cell to the screen and back
- [Decisions](adr/README.md): why it is as it is

## Run a server

- [Settings](settings.md): every variable, flag and default
- [Encrypt connections](transport-tls.md): TLS, limits, and sign-in
- [Feature flags](feature-flags.md): switch something off while the game runs
- [Observability](observability.md): traces, metrics and logs
- [Moderation](moderation.md): blocked players, and reports
- [Scalability](design/scalability.md): what one server can take, and what limits
  the next
- [Kubernetes operator](../hakurei-gameserver-operator/README.md): many servers

## Design the game

- [Game design](design/README.md): the rules, the world, the story and the look

## Help

- [Make a change](contributing/README.md): from an issue to the merge
- [Write documentation](contributing/documentation.md)
- [Issues](contributing/issues.md): labels, and what to pick up
- [Checks](contributing/ci.md): what GitHub runs, and when
