# Project

This project is bootstrapped from
[shikanime-studio/devlib](https://github.com/shikanime-studio/devlib) using the
`default` template. It uses Nix flakes with devenv for a reproducible developer
environment.

**Language:** Nix (plus any project-specific languages)

## Environment

- Enter the dev shell with `direnv allow` (or `nix develop`)
- The flake provides devenv shells with pre-configured tooling
- Cachix substituters are pre-configured for faster builds

## Structure

- `flake.nix` — Project flake (imports devlib modules)
- `.envrc` — direnv entry point
- `devenv.nix` or `devenv/` — devenv configuration (if present)

## Commit Style

- Plain-text capitalized title, no conventional-commit prefix
- Body with labels: `Design:`, `Related:`, `Closes #`
- Keep Markdown lines wrapped at 80 columns and run `nix fmt` before shipping

## Protect `main`

- Require 1 approving review
- Require linear history (no merge commits)
- Require signed commits
- Squash+rebase merge only

_Licensed under Apache-2.0. Run `nix flake check` before submitting. Keep
backward compatibility with existing consumer flakes._

## Agent skills

Agent workflow configuration lives in `docs/agents/`:

- `docs/agents/issue-tracker.md` — GitHub Issues tracker + triage labels
- `docs/agents/domain.md` — stack, structure, ADRs
- `docs/agents/workflow.md` — pipeline conventions (`to-spec`, `to-tickets`,
  `triage`)

## Stack Workflow

- Install the official GitHub extension once:
  `gh extension install github/gh-stack` (requires GitHub CLI ≥ 2.0; `gh stack`
  is in public preview and may change).
- Keep one logical change per PR; split large work into a stack of PRs.
- Create a stack: `gh stack init`, then `gh stack add` for each new branch, and
  commit on the active branch. `gh stack view` lists the stack.
- Submit/update: `gh stack submit` (add `--open` to open PRs, `--auto` to skip
  prompts). Resubmit after each change to refresh titles, bodies, and branches.
- Pull down an existing stack: `gh stack checkout <PR_NUMBER>` (also accepts a
  stack number, PR URL, or branch name).
- Rebase onto updated trunk: `gh stack rebase` (cascading), then
  `gh stack submit`.
- Land a stack: `gh stack merge` (interactive) or
  `gh stack merge <PR_NUMBER> --yes --squash` to merge up to a PR.
- Never `gh pr merge` on a stacked PR — only `gh stack merge` lands stacks.
- Never force-push stack branches; `gh stack` owns the branch pointers.
