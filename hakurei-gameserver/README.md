# hakurei-gameserver

An SDK for authoritative multiplayer servers. It runs Hakurei, but knows
nothing about it: a game describes its **rooms** (a battle, a match, a card
table), and the SDK keeps them.

| You get                                                               | Module      |
| --------------------------------------------------------------------- | ----------- |
| Rooms that change one command at a time, saved before anyone is told  | `Rooms`     |
| One owner for each room among any number of servers, and its handover | `cluster`   |
| Rooms that crash alone and start again from their last saved state     | `Rooms`     |
| Postgres connections that fail soon instead of waiting forever        | `pg`        |
| Streams that go on when their room moves to another server            | `follow`    |
| Events to a player on whichever server they are connected to          | `post`      |
| OIDC sign-in, load limits and TLS                                     | `auth`, `transport` |
| Serving gRPC, and stopping without losing a room                      | `serve`     |
| Logs, traces and metrics over OTLP                                    | `telemetry` |
| Telling an operator how busy each server is                           | `status`    |
| Feature flags through OpenFeature, changed while the server runs      | `flags`     |

A game keeps its own gRPC services, tables and rules. Rooms need Postgres to be
saved and shared; without it they live in memory, for tests and development.

## A game

```rust
use hakurei_gameserver::cluster::Cluster;
use hakurei_gameserver::{Command, Game, Room, Rooms, Step, StoreError};

/// A lamp that anybody can switch.
#[derive(Clone)]
struct Lamp(bool);

impl Room for Lamp {
    const TABLE: &'static str = "lamp";
    type Setup = ();
    type State = bool;

    fn restore((): (), on: bool) -> Self {
        Self(on)
    }
    fn setup(&self) -> &() {
        &()
    }
    fn state(&self) -> &bool {
        &self.0
    }
}

struct Lamps;

impl Game for Lamps {
    type Room = Lamp;
    type Effect = ();
    type Error = String;

    async fn settle(
        &self,
        _id: u64,
        _lamp: &Lamp,
        _effect: &(),
        _db: Option<&mut sqlx::PgConnection>,
    ) -> Result<(), StoreError<String>> {
        Ok(())
    }
}

#[derive(Clone)]
struct Switch;

impl Command<Lamps> for Switch {
    type Reply = bool;

    fn apply(self, _: &Lamps, lamp: &mut Lamp) -> Result<Step<bool, ()>, String> {
        lamp.0 = !lamp.0;
        Ok(Step::Changed(lamp.0, None))
    }
}

#[tokio::main]
async fn main() {
    let rooms = Rooms::new(Lamps, None, Cluster::alone());
    let id = rooms.create(Lamp(false), None).await.unwrap();
    assert_eq!(rooms.ask(id, Switch).await, Ok(true));
}
```

- **Effects** are what a change means outside its room: a prize, a player who is
  now busy. `Game::settle` writes them in the transaction that saves the room,
  so both happen or neither does.
- **Timers** let a room act by itself: `Game::timer` says when and
  `Game::on_timer` does it, on whichever server owns the room by then.
- **Bugs** in a room crash that room alone. It starts again from its last saved
  state, and who asked for the impossible gets `RoomError::Crashed`.
- **Tables** are in [schema.sql](schema.sql). Copy them into your migrations.
- **Pools** should come from `pg::pool_options`, which limits every wait.
- **Several servers** need `Cluster::new` instead of `Cluster::alone`, and a
  service that passes a request on when `Cluster::peer_for` names another owner.

[tests/nim.rs](tests/nim.rs) is a complete small game with prizes, a time limit
and two servers. `hakurei-server` is the large example: start with its
`battles.rs`. ADR-0015 records why the line is drawn here.

## On Kubernetes

[hakurei-gameserver-operator](../hakurei-gameserver-operator) runs clusters of these
servers: it starts them, adds more when the rooms need it, and updates them one at
a time. A server only has to pass `GAMESERVER_NODE_URL` to `Cluster::new`.

## Not in here yet

Names, groups, chat rules and the shared world are still in `hakurei-server`.
The SDK carries their events but does not define them. The crate is not
published, and its interface can change with the game.
