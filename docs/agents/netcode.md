# Netcode

The wire contract between the server and every client, as built. The schema is
`hakurei-proto/proto/world/world.proto`, the only copy; the server and every
client use the types that `hakurei-proto` generates from it. The design reasons
are in ADR-0007.

## Transport

- gRPC over HTTP/2 with Tonic, plaintext or TLS
  ([transport-tls.md](../transport-tls.md)).
- All services share one address and one interceptor.
- Messages are limited to 4 MiB in each direction.
- Clients receive full `World` snapshots. No event type is on the wire.

## `BattleService`

| RPC             | Request                          | Response       | Caller must own                   |
| --------------- | -------------------------------- | -------------- | --------------------------------- |
| `GetState`      | `battle_id`                      | `World`        | nothing                           |
| `Subscribe`     | `battle_id`                      | stream `World` | nothing                           |
| `Move`          | `actor`, `path`                  | `accepted`     | `actor`                           |
| `CastSpellcard` | `caster`, `card_index`, `target` | `accepted`     | `caster`                          |
| `EndTurn`       | `battle_id`                      | `accepted`     | the active entity                 |
| `Reset`         | `battle_id`                      | empty          | a practice battle, as its creator |
| `Begin` | `battle_id` | empty | a battle that waits, as its creator |

- `accepted = false` means the rules rejected the command. The reason is not
  sent.
- `path` lists every cell of the walk, not only the destination. Each cell must
  touch the one before it and costs 1 MP.
- Every request carries the `battle_id` that `SelectCharacter` returned. An
  unknown id is `NOT_FOUND`. Ids are random, and knowing one is enough to watch.
- `accepted = true` means the command is saved.
- `UNAVAILABLE` means the server cannot tell you that the command was saved.
  Read the state again before retrying. It can last a few seconds after a server
  crashed.
- `INTERNAL` means that the server failed at this command and changed nothing.
  Sending it again will most likely fail as well.
- Any server answers for any battle. A `Subscribe` stream survives a battle
  moving between servers, and ends only if its own server stops.
- `World.progress` is set by `GetState` only. `Subscribe` leaves it empty.
- While `World.waiting` is set, the battle waits for its creator's group, and
  commands are `FAILED_PRECONDITION`. `time_left_ms` counts down to the end of
  the wait, or of the turn while another player waits for it.
- `EntityState.player` names the player who commands a character.
- `World.winner` stays unset for a draw, so a client cannot tell a draw from an
  unfinished battle by that field alone.

## `LobbyService`

| RPC               | Purpose                                      |
| ----------------- | -------------------------------------------- |
| `GetSession`      | Return the caller's subject                  |
| `ListCharacters`  | Return Reimu and Marisa, with a `taken` flag |
| `SelectCharacter` | Start or join a battle; see below            |
| `DeclineSpar` | Say no to a player who asks to spar |
| `GetProgress`     | Return the caller's XP and level             |

`SelectCharacter` returns `entity` and `battle_id`. Without a `battle_id` in the
request it starts a private battle, the one of the encounter the caller stands
at; elsewhere it fails with `FAILED_PRECONDITION`, unless the server sets
`HAKUREI_SCENARIO`. With a `battle_id`, it takes a
character over in that battle, and fails with `ALREADY_EXISTS` if another player
picked it or `FAILED_PRECONDITION` if the battle has begun. At an encounter the
caller must also be within 24 cells of the creator and in no other battle. With
`with_group`, a new battle waits up to a minute for the others of the caller's
group, who find it as `call` in `GetGroup`; it does not wait if none is free. A deck or build that
the caller's level does not allow is `INVALID_ARGUMENT`.

With `spar_with`, the number of a player within 24 cells, the caller asks that
player for a duel of one against one. The other receives `SparAsked` with the
battle, and joins it with `battle_id` or says `DeclineSpar`. Without an answer
within a minute the battle ends with `called_off`. Such a battle has `sparring`
set: the one who was asked fights for another faction, so a client must not take
Hakurei's side for its player's own. It needs Postgres, changes no XP, bag or
place, takes no items, and is refused in regions where nobody fights. If the
other blocks the caller, the battle waits in vain and nobody says why.

With `ranked`, the caller plays a duel of one against one that changes the ratings of
both. They join whoever waits for one and is nearest in rating, or wait up to three
minutes in a new battle, alone on the board. They can be anywhere, and stay there.
Everybody has the deck of level 5 without spell points, and an `item` is refused. The
battle has both `ranked` and `sparring` set. Players who block each other never meet.
`battle_id` together with `ranked` is how one server passes the request to another:
any other battle than the one the caller would be sent to is `PERMISSION_DENIED`.

## `OverworldService`

| RPC           | Purpose                                                            |
| ------------- | ------------------------------------------------------------------ |
| `GetLocation` | Return the caller's cell, its region and the place they can use    |
| `Walk`        | Walk to a cell of the land, at most 48 steps away                  |
| `GiveUp`      | Leave the unfinished battle and return to the shrine, or stay after sparring               |
| `LookAround`  | Return the caller's location and up to 200 players within 24 cells |

New players start in the shrine. The server checks each walk against the land
in `hakurei-content`; the client has the same land, so only positions are on the
wire. Players see each other across the borders of regions. A walk that is not possible is `FAILED_PRECONDITION`. Others see a
player for a minute after that player's own last `LookAround`.

A player who starts a battle at an encounter is tied to it: `Location` names it in
`battle_id`, and walks and new battles are refused until it ends or the
player gives up. That deletes it, unless a friend plays on. `Reset` is refused too: to fight again, they
challenge the encounter again. A client that signs in subscribes to that battle again. Friends who
join it are tied to it in the same way. Practice battles tie nobody, and neither
does a server without a database.

The server itself brings players back to the shrine when they lose a battle.
Clients see that in the next answer to `LookAround`.

## `SocialService`

| RPC                | Purpose                                                                      |
| ------------------ | ---------------------------------------------------------------------------- |
| `GetProfile`       | Return the caller's number and name                                          |
| `Rename`           | Choose a name; `ALREADY_EXISTS` if somebody has it                           |
| `Say`              | Speak to everyone in sight, to the group or to the guild, or whisper to one player by name |
| `GetGroup`         | Return the caller's group and who invites them to one                        |
| `Invite`           | Ask a player who is in the game, by name, to form a group                    |
| `AnswerInvitation` | Join the group of a player who invited the caller, or decline                |
| `LeaveGroup`       | Leave the group                                                              |
| `GetFriends`       | Return the caller's friends, who asks to be one, and whom the caller asked and blocks |
| `AskFriend`        | Ask a player by name to be friends; agree if they asked first                |
| `AcceptFriend`     | Agree to be friends with a player who asked                                  |
| `RemoveFriend`     | End a friendship, turn somebody down, or stop asking them                    |
| `BlockPlayer` | Stop hearing from a player, who is not told |
| `UnblockPlayer` | Hear from them again |
| `ReportPlayer` | Tell whoever runs the game about a player ([moderation.md](../moderation.md)) |
| `GetGuild` | Return the caller's guild, and who invites them to one |
| `FoundGuild` | Start a guild; `ALREADY_EXISTS` if another one has the name |
| `InviteToGuild` | Ask any player by name to join the guild |
| `AnswerGuild` | Join a guild that invited the caller, or decline |
| `LeaveGuild` | Leave the guild |
| `RemoveFromGuild` | Remove a member of lower rank |
| `SetGuildRank` | Make a member an officer, a plain member, or the leader |
| `Listen`           | Stream what reaches the caller from now on, on any server                    |

Players know each other by number and name. The number never changes; a name is
unique without regard to case. Until they choose one, players are called
`Traveller` and their number.

A message is one line of at most 200 characters. The sender receives it too, so
everyone reads the same order. Whispering to somebody who is not in the game is
`FAILED_PRECONDITION`. A player can send 5 messages at once and then one a
second; more is `RESOURCE_EXHAUSTED`.

A group has two members at most, because a battle has two player characters. It
is saved, and survives a member who goes offline; it ends when only one is left.
An invitation counts for a minute. `GroupChanged` says only that something is
different: read `GetGroup` after it, and after each start of `Listen`.

Friends see each other's level, whether they are in the game, in which region,
and whether they are in a battle. Players who only asked see nothing. A player
can have 100 friends, counting those they asked. `FriendsChanged` comes when the
list changes, not when a friend enters or leaves the game: read `GetFriends` now
and then for that.

A guild has 50 members at most, and a player is in one guild. Officers and the
leader invite players and remove those below them; only the leader gives ranks.
There is always one leader: when they leave, the highest rank takes over, and
among equals whoever joined first. The guild ends with its last member.
Members see of each other what friends see. An invitation counts until it is
answered. `GuildChanged` works like `FriendsChanged`.

Events are not stored. A client that falls 64 events behind, or a fifth client of
one player on the same server, loses its stream. When a stream ends, listen
again (ADR-0014).

## `TradeService`

| RPC           | Purpose                                                           |
| ------------- | ----------------------------------------------------------------- |
| `GetBag`      | Return what the caller carries                                    |
| `Craft` | Make an item out of materials; the caller must stand in its region |
| `GetTrade`    | Return the caller's trade, and who asks for one                   |
| `AskTrade`    | Ask a player who is in the game, by name, to trade                |
| `AnswerTrade` | Begin the trade that a player asked for, or decline               |
| `OfferTrade`  | Replace what the caller would give                                |
| `AgreeTrade`  | Agree to a revision; `ABORTED` if the offers have changed since   |
| `CancelTrade` | End the trade; nobody gives anything                              |
| `GetMarket` | Return the cheapest lots of each item, and the caller's own |
| `SellLot` | Move items from the bag into a lot with one price |
| `BuyLot` | Pay for a whole lot; `ABORTED` if it is gone |
| `TakeLotBack` | Put an unsold lot back into the bag |

Whoever wins a duel at an encounter gets two of the region's material and ten
offerings (`hakurei-content/src/items.rs`), saved together with the XP. Practice gives
nothing.

Three items are made of materials, each in its own region. `SelectCharacter`
takes one of them along with `item`: it leaves the bag in the transaction that
ties the player to the battle, and helps the character they picked until that
duel ends. Practice refuses items. A character who has one keeps their deck.

A player is in one trade at a time, and a question counts for a minute. Every
offer raises the revision and takes back both agreements. When both agree, the
items change bags in one transaction; if somebody no longer has what they offer,
nothing moves. `TradeChanged`, `TradeDeclined` and `BagChanged` come through
`SocialService.Listen`: read `GetTrade` or `GetBag` after them. Read `GetBag`
after a duel as well, because no event tells of its materials.

Offerings are the money, and an item like any other: they lie in the bag and can
be traded. On the market they are the price of a lot, which is up to 999 of one
item. Selling and buying need the caller to stand in the Human Village; looking
and taking back do not. The items leave the bag when the lot is made, and the
seller gets the price without a fee of a twentieth, rounded up, when somebody
buys it. A player has ten open lots at most. After seven days a lot is hidden
from the others until its seller takes it back. `LotSold` tells the seller about a
sale; nothing tells of new lots, so clients read `GetMarket` again now and then.

Without a database, bags are empty and trades are `UNIMPLEMENTED`.

## `StoryService`

| RPC          | Purpose                                               |
| ------------ | ----------------------------------------------------- |
| `GetStory`   | Return the last story step the caller finished        |
| `FinishTalk` | Finish the current step, if it is a talk at this spot |

Story duels have no RPC. `SelectCharacter` starts them, and winning the battle
finishes their step ([story.md](../design/story.md)).

## `ContestService`

| RPC | Purpose |
| --- | --- |
| `GetContests` | Return this week's faith in each contested region, who leads it, and the caller's side |
| `Support` | Support a side, or none with an empty id; returns the same |

Weeks are those of the newspaper. A player chooses a side at most once a week,
otherwise it is `FAILED_PRECONDITION`. Leaving one always works, and does not
allow another choice before Monday. While the feature is off, the answer to it is
empty. Every winner of an encounter in a contested
region earns their side 2 faith there, or 3 while the other side leads it. The
side with more faith in the week before leads. `SellLot` and `BuyLot` work in a
region with a leader too.

## `IncidentService`

| RPC | Purpose |
| --- | --- |
| `GetIncident` | Return the incident of this week and how far everybody has come; empty in a quiet week |
| `Feast` | Take the caller's share of the feast after it, once |

Every third week has an incident, the first in week 2. It is over when players have
won three quarters as many encounters as in the week before, and at least 30.
`Feast` is `FAILED_PRECONDITION` before that, outside the region of the shrine, and
for a player who won none of these duels or was there already.

## `ErrandService`

| RPC | Purpose |
| --- | --- |
| `GetErrands` | Return the three errands of today, and what the caller has done for each |
| `DoErrand` | Do the next part of one at the place where the caller stands |

Errands are the same for everybody and change at midnight UTC. `DoErrand` hands over
the materials, takes a message, or delivers it. It is `FAILED_PRECONDITION` anywhere
else than at the place of the person concerned, without enough of the material, and
for an errand that is done, and `NOT_FOUND` for one that nobody asks for today.

## `RankService`

| RPC | Purpose |
| --- | --- |
| `GetRanking` | Return the caller's rating, the ten best players, and whether somebody waits for a duel |

Everybody begins at 1000. A duel moves up to 32 points from one player to the other,
16 between equals. `SelectCharacter` with `ranked` starts one. Players whom the caller
blocks are missing from the list, and keep their places.

## `NewsService`

| RPC | Purpose |
| --- | --- |
| `GetNewspaper` | Return an issue of the weekly newspaper, or the latest with 0 |
| `Donate` | Give offerings to the shrine; the caller must stand in its region |

Weeks begin on Monday at midnight UTC. Issue n is about week n and can be read
when that week is over; before that it is `NOT_FOUND`. The first week began on 28
December 2026. An issue names the players who won a duel before anybody else did,
and the three who gave most, without those whom the reader blocks. It says which
duels were lost most often, but not by whom. Only duels at encounters count, and
one that two players fight counts once. No event tells of a new issue.

## `FeatureService`

| RPC           | Purpose                                       |
| ------------- | --------------------------------------------- |
| `GetFeatures` | Return the features that the caller cannot use |

Whoever runs the game can switch a feature off at any time, for everybody or for
some players ([feature-flags.md](../feature-flags.md)). Requests that need it are
then `FAILED_PRECONDITION` with `switched off for now: <feature>`, even if the
client never asks this service. The desktop client asks every 10 seconds, and
hides what is off. No event tells of a change. Against a server without this
service, treat every feature as on.

## Identity

- The subject stays between a client and the server. Never send a player the
  subject of another one; use `Player` instead.
- With SSO on, clients send `authorization: Bearer <id token>`. The `sub` claim
  is the subject. A handler returns `UNAUTHENTICATED` when no subject is
  present.
- In dev mode every caller is `dev`. Test clients that need several players send
  an `x-hakurei-subject` header instead.

## Changing the contract

1. Edit `hakurei-proto/proto/world/world.proto`.
2. Add fields; do not renumber or reuse them.
3. Keep rules in `step`. A handler authenticates, checks ownership, and maps
   types.
4. Give a new feature a flag: see "Add a feature" in
   [feature-flags.md](../feature-flags.md).
5. Update this page.

## Smoke test

Against a running server in dev mode:

```sh
cargo run -p hakurei-server --example smoke -- --addr http://127.0.0.1:50051
```

It starts a private battle, reads the state, asks to move entity 0 and reads the
state again.
