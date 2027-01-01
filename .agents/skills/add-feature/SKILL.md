---
name: add-feature
description:
  Use to add something that players can do or see, from the flag and the call to
  the window and the docs. Says in which order, and what it must never do.
---

# Add a feature

`git show 4506555` is a whole one: the errands. Copy its shape.

1. **Look at the plan.** `docs/design/gdd.md` says what the feature is for. If it
   is not there and the task does not explain it, ask.

2. **Data**, in `hakurei-content`, with tests that it makes sense.

3. **Flag.** Add a value to `enum Feature` in
   `hakurei-proto/proto/world/world.proto`, with the next free number. Add the flag
   with the same name to `manifests/base/flags.json`, on.
   `FEATURE_SHARED_DUELS` is `shared-duels`.

4. **Call**: the skill `change-the-wire`.

5. **Table**, if something is saved: the skill `change-database`.

6. **Refuse it when it is off**, before anything new begins:

   ```rust
   let (subject, player) = self.social.caller(&request).await?;
   let features = &self.social.features;
   features.require(Feature::Errands, &subject).await?;
   ```

7. **Window**: the skill `change-the-screen`. Hide it with
   `self.has(Feature::…)`.

8. **Tests**: who may do it, what is refused, twice at once, and in
   `hakurei-server/tests/features.rs` what happens to things in progress when it
   is switched off.

9. **Docs**, in the same pull request:

   | Page                          | What                                     |
   | ----------------------------- | ---------------------------------------- |
   | `docs/feature-flags.md`       | a row: what happens while it is off      |
   | `docs/guide`                  | how a player uses it, and its key        |
   | `docs/api.md`                 | the calls                                |
   | `docs/design/data-model.md`   | the tables                               |
   | `docs/design/gdd.md`          | "Proposed" becomes "in the game"         |

## Rules

- **Off stops what is new.** Reading, leaving, declining, cancelling and taking
  back stay open. What players own stays theirs.
- **The server refuses, the client hides.** One without the other is not done.
- **Nothing is for sale, nothing is drawn by chance, nobody gets stronger than
  others by paying or by being there every day.**
- **One transaction.** What leaves one place and arrives in another is saved
  together, or not at all.
- **Players are `Player`**, with a number and a name. Never send a subject.
- **It works with two servers**, and when one stops. Nothing that matters is only
  in the memory of one.
- **Without a database** it says so, or is empty. It does not crash.
