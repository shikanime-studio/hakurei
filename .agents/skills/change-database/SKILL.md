---
name: change-database
description:
  Use to add or change a table, a column or a query of Postgres, and the store
  that reads it.
---

# Change the database

1. Add a file to `hakurei-server/migrations`, with the next free number:
   `0039_create_<table>.sql`. Look at `main` and the open pull requests first: two
   files with one number can't both be merged.
2. Begin it with a comment that says what a row is, and what it is worth when it
   is old.
3. Write the store, in `hakurei-server/src/<subject>.rs`: a struct with
   `pool: Option<Pool>`. Copy `hakurei-server/src/errands.rs`.
4. Add it to `ServerState` in `hakurei-server/src/bootstrap.rs`.
5. Test it with a real Postgres: the skill `write-tests`.
6. Draw it in `docs/design/data-model.md`, with what the next one has to know.

If the server does not see a new file, it was not compiled again: run
`touch hakurei-server/src/db.rs`.

## Rules for a migration

- **One on `main` never changes**, not even its comments. Servers keep a checksum,
  and stop when it differs. Write another one.
- **The old server still runs** while the new one starts, and may come back. Add
  what both can live with. Take something away only once nothing uses it.
- **It is quick.** Players wait for it.

## Rules for a query

- Use `hakurei_gameserver::pg::Pool`, never `sqlx::PgPool`. sqlx waits forever for
  a database that went silent.
- Values go in with `bind`, never into the text.
- Players are `account.number` in every new table. Only `account`, sheets, bags and
  places have the subject.
- Who changes several rows locks them in an order that everybody keeps: the bag of
  the lower subject first, and in it the lower item first. Otherwise two of them
  wait for each other.
- Let the database decide who was first: `ON CONFLICT DO NOTHING`, or `UPDATE …
  WHERE` what was read, and then `rows_affected()`. Never read, decide, and write.
- What a duel changes is written in `BattleRules::settle`, in the transaction that
  saves the duel.
