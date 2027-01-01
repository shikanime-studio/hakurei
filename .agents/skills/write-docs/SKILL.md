---
name: write-docs
description:
  Use to write, change or move a page of the docs, a README, an AGENTS.md, a skill
  or a decision record (ADR).
---

# Write docs

`docs/contributing/documentation.md` has the kinds of page, their shape and the
style. Read it before you write a new page.

1. Find who it is for:

   | Reader                              | Place                                    |
   | ----------------------------------- | ---------------------------------------- |
   | a player                            | `docs/guide`                             |
   | who builds the game, or runs it     | `docs`                                   |
   | who uses one crate                  | its `README.md`                          |
   | an agent, in every task             | `AGENTS.md`                              |
   | an agent, in one folder             | the `AGENTS.md` there                    |
   | an agent, for one kind of task      | `.agents/skills/<task>/SKILL.md`         |
   | who asks later why it is so         | `docs/adr`                               |

2. Look for a page that already says it. Correct that one.

3. Write it, and check every name, command and number against the code.

4. Add a new page to the list in `docs/README.md`, and a new skill to the table in
   `AGENTS.md`.

5. Run the test. It finds links that lead nowhere, and files and crates that are
   not there:

   ```sh
   cargo test -p hakurei-docs
   ```

## Rules

- Say a thing once, and link to it.
- Describe what is, not what was or what you changed.
- Lines have at most 80 characters. Rows of a table may be longer.
- For agents: short sentences, commands that can be copied, and when to stop. At
  most 160 lines.
- The description of a skill says when to use it. It has no colon followed by a
  space.
- What a test or a linter can check goes there, and not in a page.
- The repository is public. Leave out secrets, private addresses, names of people
  and security problems that are not fixed.
- `docs/design/NORTH-STAR.md` changes only when the owner asks for it.

## A decision

Write one when somebody will ask why, and the code can't answer. Copy
`docs/adr/0016-feature-flags.md`: Status, Date, Context, Decision, Alternatives,
Consequences. Take the next number. An accepted one is not rewritten: a new one
replaces it, and the old one says so.
