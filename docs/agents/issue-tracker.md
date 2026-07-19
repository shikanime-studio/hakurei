# Issue Tracker

Work is tracked in **GitHub Issues** for this repository.

- Remote: `github.com/shikanime-labs/project-hakurei`
- Create: `gh issue create --repo shikanime-labs/project-hakurei`
- List: `gh issue list --repo shikanime-labs/project-hakurei`

## Triage Labels

| Label             | Role                                            |
| ----------------- | ----------------------------------------------- |
| `needs-triage`    | Awaiting triage                                 |
| `needs-info`      | More information required from reporter         |
| `ready-for-agent` | Triage complete; safe to delegate to an agent   |
| `ready-for-human` | Triage complete; needs human decision or review |
| `bug`             | Something isn't working                         |
| `enhancement`     | New feature or request                          |
| `documentation`   | Improvements or additions to documentation      |
| `duplicate`       | Already exists                                  |
| `invalid`         | Doesn't seem right                              |
| `question`        | Further information requested                   |
| `wontfix`         | Will not be worked on                           |

The first four are workflow-owned (created during bootstrap). The rest are
pre-existing repo labels reused as-is.

## Flow

1. New issue → apply `needs-triage`.
2. Triage: ask for detail with `needs-info`, or set `ready-for-agent` /
   `ready-for-human`.
3. `ready-for-agent` issues feed `to-spec` → `to-tickets`.
