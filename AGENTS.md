# Project

This project is bootstrapped from
[shikanime-labs/devlib](https://github.com/shikanime-labs/devlib) using the
`default` template. It uses Nix flakes with devenv for a reproducible developer
environment.

**Language:** Rust (Nix for the dev shell and packaging)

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
- Bot PRs: the reviewer takes the lead — the bot author never acts on
  review comments, so apply the verdict at review time (merge clean PRs,
  fix or close broken ones) instead of commenting and waiting.

## Protect `main`

- Require 1 approving review
- Require linear history (no merge commits)
- Require signed commits
- Squash+rebase merge only

_Licensed under the Business Source License 1.1 (see LICENSE); Change License
Apache-2.0, Change Date 2030-10-18. Run `nix flake check` before submitting.
Keep backward compatibility with existing consumer flakes._

## Agent skills

Agent workflow configuration lives in `docs/agents/`:

- `docs/agents/issue-tracker.md` — GitHub Issues tracker + triage labels
- `docs/agents/domain.md` — stack, structure, ADRs
- `docs/agents/workflow.md` — pipeline conventions (`to-spec`, `to-tickets`,
  `triage`)

## Stack Workflow

- `gh stack` / `ghstack` were REMOVED org-wide (2026): use plain
  `gh pr create --head <org>:<branch>`; stacked work lands as sequential PRs.

## Game server quick facts

- Wire contract is `BattleService` (ADR-0007): GetState / Move / CastSpellcard /
  EndTurn / Subscribe / Reset. No event stream on the wire.
- A battle starts with `LobbyService.SelectCharacter`, which returns the
  `battle_id` every `BattleService` call needs. It is the battle of the encounter
  the player stands at. Anywhere else the call is refused, unless
  `HAKUREI_SCENARIO` names a scenario to practise.
- Zones, their grounds and their places are data in
  `hakurei-content/src/zones.rs`; `land.rs` joins them into the one map.
- `packs/` adds content on top of that: characters, duels, places, chapters of the
  story and small WebAssembly scripts, without a change of the program. New
  content belongs there where the format allows it: `docs/content-packs.md`.
- Every feature has an OpenFeature flag, so that it can be switched off while
  the game runs. A new one needs its own: `docs/feature-flags.md`.
- Tests start their own server. The Postgres ones need `DATABASE_URL` and
  `cargo test -p hakurei-server -- --include-ignored`.
