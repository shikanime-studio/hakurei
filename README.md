# Hakurei

An online game with turn-based duels on a grid, in the world of Touhou. Everyone
plays in the same Gensokyo. The way of fighting is inspired by Dofus.

**State:** the story, the open world and its duels can be played, alone or in
pairs. There is no public server yet, so you run both sides from this code.

Hakurei is an unofficial fan work. Touhou Project is by ZUN and Team Shanghai
Alice.

## Run it

```sh
direnv allow   # or: nix develop --no-pure-eval

# Terminal 1: the server
cargo run -p hakurei-server -- --addr 127.0.0.1:50051

# Terminal 2: the game
cargo run -p hakurei-app
```

[Get started](docs/guide/get-started.md) takes you from there to your first duel.

## Documentation

| You want to                       | Read                                                 |
| --------------------------------- | ---------------------------------------------------- |
| play                              | [the guide](docs/guide/README.md)                    |
| build it and change it            | [Develop Hakurei](docs/develop.md)                   |
| know how it's built, and why      | [Architecture](docs/design/architecture.md)          |
| add people, duels or a chapter    | [Content packs](docs/content-packs.md)               |
| run a server for others           | [the docs](docs/README.md#run-a-server)              |
| send a change                     | [Contributing](CONTRIBUTING.md)                      |
| work on it as an agent            | [AGENTS.md](AGENTS.md)                               |

[All pages](docs/README.md) are in `docs`.

## Crates

| Crate                                                      | What                                                  |
| ---------------------------------------------------------- | ----------------------------------------------------- |
| [hakurei-core](hakurei-core)                               | The rules of a duel, as one pure function             |
| [hakurei-content](hakurei-content)                         | The land, people, duels and items. Reads the packs    |
| [hakurei-proto](hakurei-proto)                             | The gRPC schema, and the types made from it           |
| [hakurei-server](hakurei-server)                           | The server: the game's services, and what is saved    |
| [hakurei-gameserver](hakurei-gameserver)                   | The SDK below it, for any game with rooms             |
| [hakurei-gameserver-operator](hakurei-gameserver-operator) | Runs clusters of these servers on Kubernetes          |
| [hakurei-app](hakurei-app)                                 | The game on the screen, made with gpui                |
| [hakurei-client](hakurei-client)                           | A client without a screen, for programs               |
| [hakurei-login](hakurei-login)                             | Sign-in of the game and the launcher                  |
| [hakurei-launcher](hakurei-launcher)                       | What players install: downloads and starts the game   |
| [hakurei-downloads](hakurei-downloads)                     | Gives out the launcher and the game                   |
| [hakurei-agent](hakurei-agent)                             | A player without a person                             |
| [hakurei-playtest](hakurei-playtest)                       | Lets agents play, and writes down how it went         |
| [hakurei-script](hakurei-script)                           | For who writes a script of a content pack             |
| [hakurei-script-host](hakurei-script-host)                 | Runs these scripts, sealed off                        |
| [hakurei-docs](hakurei-docs)                               | Tests the links and the instructions in this repository |

## License

[Business Source License 1.1](LICENSE) © Shikanime Deva. Using it in production
needs a commercial license until 2030-10-18. Then it is under Apache-2.0, or
GPL-2.0-or-later.
