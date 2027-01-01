---
name: change-the-wire
description:
  Use to add or change a call or a message between the client and the server, in
  world.proto, its handler and who calls it.
---

# Change a call

The contract is `hakurei-proto/proto/world/world.proto`, and `docs/api.md`
explains it.

1. Look whether a call already gives it. Clients get whole states, not events
   (ADR-0007), so most new things are a field of an answer.
2. Change `world.proto`. Say in a comment what each call and field means, and
   what it is when it is empty.
3. Answer it, in the module `<subject>_service.rs` of `hakurei-server/src`:
   1. who asks: `self.social.caller(&request)`, or `auth::require_subject`
   2. whether the feature is on: `features.require`
   3. whether they may, and whether it makes sense
   4. the work, which is in the store or in `hakurei-core`, not here
4. For a new service, add it to `ServerState`, to the guarded services and to the
   router, all in `hakurei-server/src/bootstrap.rs`.
5. Ask for it in the game: `hakurei-app/src/social_link.rs`, or `world_link.rs`,
   `net.rs` and `story_view.rs` for what they already ask.
6. Test the handler in `hakurei-server/tests`, without a network, as
   `hakurei-server/tests/errands.rs` does.
7. Describe it in `docs/api.md`.

## Rules

- **Only add.** Never renumber, rename for another meaning, or reuse a field. Who
  plays with yesterday's game still gets an answer that they understand.
- **What is missing has a meaning.** An older server leaves a new field empty: the
  client must cope.
- **No rule in a handler.** It checks who asks, and passes it on.
- **Any server answers.** When a duel is on another one, the request is passed on.
  Copy how `hakurei-server/src/battle_service.rs` does it.
- **Never send a subject** to somebody else. `Player` has the number and the name.
- **An event only says that something changed.** The client then asks for it. Events
  are lost when a stream ends.
