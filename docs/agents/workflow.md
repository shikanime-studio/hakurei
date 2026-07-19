# Agent Workflow

These files define how the `to-spec`, `to-tickets`, and `triage` skills operate
in this repo.

## Source of truth

- `issue-tracker.md` — where issues live and the triage label set.
- `domain.md` — stack, structure, ADRs.

## Conventions (from repo `AGENTS.md`)

- 1 commit == 1 PR via `ghstack`.
- Amend + `ghstack` to resubmit; `ghstack land` on head PR.
- Never `gh pr merge`; never force-push ghstack branches.
- Commit: plain-text capitalized title, body with `Design:` / `Related:` /
  `Closes #`. Wrap Markdown at 80 cols, run `nix fmt`.
- Protect `main`: 1 approving review, linear history, signed, squash+rebase.

## Pipeline

1. `triage` — apply labels per `issue-tracker.md`; move to
   `ready-for-agent`/`ready-for-human`.
2. `to-spec` — turn a `ready-for-agent` issue into a spec (Problem/Solution).
3. `to-tickets` — split the spec into tracer-bullet tickets.
