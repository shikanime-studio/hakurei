# ADR-0020: Content packs

Status: Proposed

Date: 2026-12-30

## Context

Characters, duels, places and the story were Rust constants in
`hakurei-content`. To add a region was to change the program, build it for each
system and ship it to every player (ADR-0018). Whoever writes a story or draws a
person had to know Rust.

Splitting the game into services would not help: content is needed by the server
and by the client, and neither wants to ask another program for it during a duel.

## Decision

**A pack is a folder of data files.** It adds characters with their cards,
duels, places, ground and a chapter of the story, together with their pictures.
`docs/content-packs.md` describes the format. The packs of the game are in
`packs/`, one for each chapter so far.

**The rules stay in Rust.** A pack uses the kinds of cards that
`hakurei-core` knows. A new kind of card, item or service is a change of the
program.

**The base game does not depend on a pack.** `hakurei-content` still holds
every zone and the residents that no story needs, and has to pass its checks
without any pack. Then there is no story, but a land with its usual duels. So
the Bamboo Forest and Mokou, whom chapter 2 needs, stay there. Eientei builds
its house on that forest.

**Packs are read once, when a program starts,** and joined with the built-in
content into one `Catalog`. The rest of the code asks the catalog and cannot
tell the two apart. Everything is checked then: unknown fields, missing duels,
places nobody can reach. One mistake stops the server from starting, because half
of a story is worse than yesterday's server.

**Server and client read the same files.** The server has them in its image and
the launcher brings them to players, who download only what changed. Each side
makes a hash of the rules and the text it read. The server tells its own, and the
client asks the player to restart if the two differ. The server decides
everything in a duel, so an old client can show something wrong, but not cheat.

**Scripts for what a table cannot say.** A pack may bring WebAssembly modules.
The server calls one at the start of its owner's turn. It sees the board, may
declare one of the cards that the pack gives it, and may remember up to 16
numbers. Then the usual AI plays the turn.

- Battles are saved and go on after a crash or on another server, so a script
  must give the same answer to the same turn. It gets no clock, no chance, no
  files and no network, and each call starts afresh. What it remembers is part of
  the saved battle.
- What a script wants goes through the same rules as a card of a player.
- A call may take 5 million steps and 8 MB. A script that fails or takes longer
  has no say in that turn, and the duel goes on.
- `wasmi` runs them. It is an interpreter in plain Rust, so it adds no compiler
  to the server. A call takes a few milliseconds even in a debug build.

The built modules are in the repository, so that a change of a table needs no
extra compiler. A test plays the source and the module side by side.

**Two flags** (ADR-0016): `content-packs` stops new duels and story steps from
packs, and `boss-scripts` stops scripts in new duels.

## Considered

- *Content as its own service.* Every duel would wait for the network and could
  fail with it, for data that changes with a release anyway.
- *Native plugins (`dlopen`).* Rust has no stable binary interface, they must be
  built for each system, and a mistake in one takes the server down.
- *Data only.* It covers nearly everything. But each clever boss would add
  another field to the format, until the format is a poor language.
- *Lua or Rhai instead of WebAssembly.* Easier to start with. But authors would
  leave the language and the tests of the rest of the game, and limits on time
  and memory are weaker.
- *Everything in packs.* The duels that the balance checks and the enemies' tiers
  are built around, and the land itself, would gain nothing. They stay in Rust.

This changes one point of ADR-0018, which kept story and rules in the program
because both sides must have the same version. The hash above now covers that.

## Consequences

- A chapter, a duel or a line of text reaches players without a new program. The
  server still has to be deployed, together with the downloads.
- The compiler no longer checks the content of a pack. The tests of
  `hakurei-content` read every pack in `packs/`, so CI does.
- Not in the format yet: whole new zones, items, playable characters and sides
  that the game does not know. A duel can only name one of the existing sides.
  Each needs its own look at what the client draws and what the database keeps.
- Class numbers and the ids of story steps are saved. They can never be given to
  something else, not even after a pack is gone.
- If a pack is taken out, its duels that still run go on without their scripts, and
  a player in the middle of its chapter has no next step until it is back.
- Packs come from this repository or from whoever runs the server. The limits on
  scripts guard against mistakes. Packs from strangers would need more thought.
