---
name: finish-change
description:
  Use when the code is done, to run the checks, update the docs, commit and
  open the pull request.
---

# Finish a change

Do all of it, in this order.

1. **Check** each crate that you changed. Repair what fails, then run only that
   again.

   ```sh
   cargo clippy -p hakurei-server --all-targets
   cargo test -p hakurei-server -- --include-ignored   # with DATABASE_URL
   ```

   Then the crates that use it: `cargo test --workspace --exclude hakurei-app`.

2. **Docs**, in the same pull request:

   | You changed                            | Also change                            |
   | -------------------------------------- | -------------------------------------- |
   | what players can do, or a key          | `docs/guide`                           |
   | a call                                 | `docs/api.md`                          |
   | a table or a type that is saved        | `docs/design/data-model.md`            |
   | a flag                                 | `docs/feature-flags.md`                |
   | a setting                              | `docs/settings.md`                     |
   | how the parts work together            | `docs/design/architecture.md`          |
   | what a pack can hold                   | `docs/content-packs.md`                |
   | a path that an `AGENTS.md` or a skill names | that file                         |

   Then `cargo test -p hakurei-docs`.

3. **Format**: `nix fmt`. Without Nix, run `cargo fmt`, and say in the pull
   request that the rest was not formatted. Wrap Markdown at 80 characters
   yourself. Rows of a table may be longer.

4. **Look at the diff**: `git diff`. Take out what the task did not ask for.

5. **Commit** on a branch, never on `main`.

   ```text
   Accept the keys of accounts.shikanime.studio

   Accounts signs with Ed25519 keys, and the servers only took RS256: no
   player could have signed in.

   Design:

   - Each key of the issuer says which algorithm it signs with.

   Related: #123
   Signed-off-by: Name <email>
   ```

6. **Open the pull request**, with the title of the commit, and:

   ```md
   # Why

   ## What

   ## Verification

   ## References
   ```

   Under Verification, write the commands that you ran and what they said. If
   one failed or was not run, say that too. For a change that one can see, add a
   picture.

   A change of `world.proto`, of the land or of a pack says that server and game
   have to go out together, when that is so.

Do not merge, deploy, tag, or push to `main` by yourself.

## Commit style

- Plain-text title with a capital letter. No prefix: not `feat:`, not
  `fix(app):`
- Body says why, with labels: `Design:`, `Related:`, `Closes #`
- `Signed-off-by`, with `git commit --signoff`
- One subject for each pull request. A repair that you found on the way gets its
  own
- Bot PRs: the reviewer takes the lead. The bot author never acts on review
  comments, so apply the verdict at review time (merge clean PRs, fix or close
  broken ones) instead of commenting and waiting

## Protect `main`

- One approving review
- Linear history: squash or rebase merge only
- Signed commits
