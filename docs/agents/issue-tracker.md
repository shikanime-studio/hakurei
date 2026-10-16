# Issue Tracker

Work is tracked in **GitHub Issues** for this repository.

- Remote: `github.com/shikanime-studio/hakurei`
- Create: `gh issue create --repo shikanime-studio/hakurei`
- List: `gh issue list --repo shikanime-studio/hakurei`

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

## Classification Scheme (priority / effort / strategy)

Every actionable issue ALSO carries a 3-axis label set so a frontier AI (or a
later session) can pick up work by sorting on these without re-deriving context.
Labels are a controlled vocabulary — do not invent free-form values.

### Axis 1 — Priority (`priority:`)

| Label         | Meaning                                                           |
| ------------- | ----------------------------------------------------------------- |
| `priority:p0` | Immediate — unblocks the v1.2 playtest loop or fixes a regression |
| `priority:p1` | High — panel-flagged gap, directly lifts a critic score           |
| `priority:p2` | Medium — worthwhile, not on the critical path                     |
| `priority:p3` | Low — backlog / nice-to-have                                      |

### Axis 2 — Effort (`effort:`)

| Label       | Meaning                                                         |
| ----------- | --------------------------------------------------------------- |
| `effort:S`  | Small: single file, local, <1h                                  |
| `effort:M`  | Medium: few files, one subsystem, <1 day                        |
| `effort:L`  | Large: crosses subsystems, needs gate re-run + design, 1-3 days |
| `effort:XL` | Epic: multi-system, architecture decision, >3 days              |

### Axis 3 — Strategy (`strat:`)

| Label             | Meaning                                |
| ----------------- | -------------------------------------- |
| `strat:core`      | Progression / combat core loop spine   |
| `strat:retention` | MMO retention & new-player respect     |
| `strat:combat`    | Boss AI / tactical depth               |
| `strat:release`   | Build / packaging / CI / shipping      |
| `strat:security`  | Auth / transport / ownership hardening |
| `strat:content`   | World / social / economy / MP features |

## How a frontier AI picks up work

1. List open issues filtered by label, e.g.
   `gh issue list --repo shikanime-studio/hakurei --label priority:p1 --label effort:S`
2. Sort by `priority:` (p0 → p3) then by `effort:` (S → XL) — low-effort
   high-priority items are the safest autonomous wins.
3. Respect the gate: any change touching `hakurei-core/src/world/**` must re-run
   `cargo test -p hakurei-core --test leveled_balance` (48/48 decisive, no
   stalls) and keep the per-tier win rate inside [20%, 80%].
4. Panel-flagged issues (Casual/MMO/Touhou/Accessibility scores) are the
   evidence base — read the dossier reference in the issue before implementing.

## Flow

1. New issue → apply `needs-triage`.
2. Triage: ask for detail with `needs-info`, or set `ready-for-agent` /
   `ready-for-human`, and apply the 3-axis labels above.
3. `ready-for-agent` issues go through the development loop documented in
   `workflow.md` (issue-first → branch → implement → adversarial self-review →
   PR → `sks-land` squash-merge → deliberate close). For issue authoring itself
   use `sks-issue-workflow` (create → refine → triage).
4. **Panel before every cycle:** run a wide playtest panel and let its findings
   re-prioritize the backlog (see `workflow.md`).
