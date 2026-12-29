# Moderation

Players can block and report each other. Blocking works at once and by itself.
Reports wait for whoever runs the game.

## Blocking

A block works one way. Whoever blocks somebody no longer gets from them:

- anything they say: nearby, in the group, in the guild or as a whisper
- invitations to a group or a guild, questions to trade or to be friends

It also ends what the two share: their friendship, their group and their open
trade. They stay in the same guild, and they still see each other on the map.

The blocked player is not told. Their messages look sent to them, and their
invitations stay without an answer. The one who blocks has to unblock them before
whispering to them or asking them for anything.

## Reports

Reports are rows in the table `report`. Nothing in the game shows them, and
nothing happens to the reported player by itself. To read the open ones, the
oldest first:

```sql
SELECT id, created, reported, name, reason, note, heard
FROM report WHERE closed IS NULL ORDER BY created;
```

- `reported` and `reporter` are the numbers of players (`account.number`). A
  number never changes. `name` is what the player was called at that time.
- `heard` has the last messages that the reporter's client got from that player.
  The server does not keep chat, so it cannot confirm them. A changed client can
  send anything here. Compare several reports before you act.
- A player can send 10 reports a day.

After looking at a report, close it:

```sql
UPDATE report SET closed = now() WHERE id = 1;
```

Reports hold what people wrote. Delete closed ones when you no longer need them:

```sql
DELETE FROM report WHERE closed < now() - interval '90 days';
```

There is no command to mute or ban a player yet. The switch `chat` can take the
chat away from one player ([feature-flags.md](feature-flags.md)), but keep that
file private when it names one.
