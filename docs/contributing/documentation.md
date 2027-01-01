# Write documentation

Each page does one job for one reader. Choose the kind of page first, then write it
in the shape below. These are the rules of
[shikanime-studio/websites](https://github.com/shikanime-studio/websites), for a
repository without a website of its own: people read these pages on GitHub.

## Choose the kind of page

| Kind            | Write it when the reader wants to       | Title                         |
| --------------- | --------------------------------------- | ----------------------------- |
| Overview        | know what something is, and where to go | its name: "Hakurei"           |
| Get started     | get a first result in a few minutes     | "Get started with Hakurei"    |
| Guide           | do one thing                            | starts with a verb: "Encrypt connections" |
| Concept         | understand how or why                   | a noun: "Architecture"        |
| Reference       | look up a value or a name               | what is in it: "Settings"     |
| Troubleshooting | fix something that doesn't work         | "Troubleshoot Hakurei"        |

When a page has two jobs, split it, and link one to the other.

## Choose where it goes

| For                                     | Write it in                     |
| --------------------------------------- | ------------------------------- |
| people who play                         | `docs/guide`                    |
| people who build it, run it or call it  | `docs`                          |
| people who decide, write or draw        | `docs/design`                   |
| people who help                         | `docs/contributing`             |
| who asks later why it is so             | `docs/adr`                      |
| who uses one crate                      | the `README.md` of the crate    |
| agents, in every task                   | the `AGENTS.md` of the root     |
| agents, in one folder                   | the `AGENTS.md` of the folder   |
| agents, for one kind of task            | `.agents/skills/<task>/SKILL.md` |

Don't explain the same thing twice. Link from one to the other.

The overview of a folder is its `README.md`, because GitHub shows that one.

## Shape of a page

### Overview

1. One paragraph: what it is, and who it's for
2. How to get it
3. **What you can do**: the tasks, each with a link to its guide
4. Limits, and what happens to the reader's data
5. **Learn more**

### Get started and guide

1. One or two sentences: what the reader has at the end
2. **Before you begin**: what they need, as a list. Leave it out when it's nothing
3. The steps, under headings that start with a verb
4. **What's next**: three links at most

### Concept

1. One paragraph that answers the title
2. A diagram in Mermaid, when there are parts that work together
3. The explanation. Put steps in a guide, and link to it

### Reference

Tables, complete and in a clear order. Put explanations elsewhere.

### Troubleshooting

One heading for each problem, in the words of who has it. Under it, the cause and
what to do.

## Style

- **Talk to the reader**: "you", in the present, with short sentences.

- **Number the steps**, one action in each. Say where first, then what.

- **Write what's on the screen** in bold, exactly as it's there. Write code, paths and
  keys as `code`.

- **Write titles in sentence case**, and don't skip a level.

- **Name links after the page** that they lead to, never "here".

- **Set a warning apart**, before the step that it's about:

  ```md
  > **Caution:** This deletes every duel.
  ```

  Use **Note** for what's good to know, and **Caution** for what loses data or can't
  be undone.

- **Leave out what goes stale**, such as how many duels there are. Link to the file
  that decides. Keep a number only when the reader needs it to act.

- **Wrap lines** at 80 characters or a little later. Rows of a table may be longer.

> **Caution:** This repository is public. Leave out secrets, private addresses, names
> of people, and security problems that aren't fixed.

## Add a page

1. Write it, in the folder from the table above.

2. Add it to the list in [Hakurei documentation](../README.md), or nobody finds it.

3. Check it. This finds links and files that are not there:

   ```sh
   cargo test -p hakurei-docs
   ```

4. Format it with `nix fmt`.

## Write for agents

An agent reads the `AGENTS.md` of the root in every task, then the one of the folder
that it changes, then the skill of its task. So each has to be short.

- At most 160 lines, in short and plain sentences. Less able agents read them, too.
- Say what to do and what to copy. Put the reasons in a page for people.
- Write commands that can be copied from the root of the repository.
- Say when to stop and ask.
- The `AGENTS.md` of a folder says what it is, how to check it, where things are, and
  what to be careful with.
- A skill begins with its `name` and a `description` that says when to use it. Add it
  to the table in the root `AGENTS.md`.

What a test or a linter can check belongs there, and not in a page.

`hakurei-docs` refuses a file for agents that is too long, or that names a path, a
crate or a test that is not there. A path with `<` or `*` in it isn't looked up.
