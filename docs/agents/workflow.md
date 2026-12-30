# Agent Workflow

How agent-driven development runs in `shikanime-studio/hakurei`. This is the
living playbook — it supersedes any `ghstack`-era notes (the org removed
`gh stack`; we land plain GitHub PRs via `sks-land`).

## Source of truth

- `issue-tracker.md` — where issues live, the triage label set, the 3-axis
  classification scheme, and the gate rule.
- `domain.md` — stack, structure, ADRs.
- `docs/agents/netcode.md` — transport / RPC / A2A contract.
- `docs/design/*` — GDD, NORTH-STAR, architecture, KPIs.

## The development loop (sks-dev-workflow)

Each unit of work is one issue → one branch → one PR → one squash-merge → one
deliberate issue close. The loop used and proven in the v1.2 progression spine
(issues #84/#79/#227/#229/#233/#234, then #236/#230/#214/#244/#245,
\#243/#250/#251/#249/#252) runs as:

1. **Issue-first.** Every change starts as a GitHub issue with a `- [ ]` ledger
   of command-decidable acceptance criteria. Use `sks-issue-workflow` (create →
   refine → triage) to land a stable, labeled issue before code.
2. **Branch off `main`.** Name `feat/<n>-<slug>` / `fix/<n>-<slug>` /
   `<owner>/<slug>`. No commits directly to `main`.
3. **Implement.** Minimalism ladder (YAGNI → reuse → stdlib → platform → dep);
   Rust edition 2021; locally-GENERATED placeholder art only.
4. **Adversarial self-review.** `gh pr diff` and read the branch as if hostile.
   For sim/AI changes, re-run the gate (step 6) _before_ opening.
5. **Open PR.** Plain
   `gh pr create --repo shikanime-studio/hakurei --head shikanime-studio:<branch> --base main`.
   Multi-line bodies use `--body-file` (write the body to an absolute Windows
   path first — heredoc to `$TEMP` fails under this shell). Trailers:
   `Related: <url>`, `Co-authored-by: Automata <automata@shikanime.studio>`.
6. **Gate (sim/AI changes only).** Any edit under `hakurei-core/src/world/**`
   MUST re-run
   `cargo test -p hakurei-core --test leveled_balance --target x86_64-pc-windows-gnu -- --nocapture`
   → **48/48 decisive, no stalls, per-tier win rate ∈ [20%, 80%]**. This is the
   authoritative balance check; in-process simulation beats intuition. A mutual-
   elimination (sudden-death chip kills everyone) is a RESOLVED terminal draw,
   not a stall (#262). On a true tick-cap draw the gate prints a `[stall262]`
   per-entity dump — read it before debugging.
7. **Land.** `sks-land` (squash-merge via `gh pr merge --squash --admin`; the
   `--admin` bypass satisfies branch protection when the user has given a verbal
   `lgtm`). Never force-push. One squash-merge per PR, base `main`.
8. **Deliberate close.** Close the issue with
   `gh issue close <N> -c "Discharged by <PR URL>"` only after the ledger is N/N
   — never rely on `Closes #` auto-close.
9. **Teardown.** Remove the local branch and force-delete the remote ref
   (`gh api -X DELETE repos/.../git/refs/heads/<branch>`).

### Standing directive: panel before every cycle

Run a wide playtest panel (multiple critic lenses — Casual, MMO, Touhou,
Accessibility, UI-UX, plus issue-driven ad-hoc lenses like Competitive /
Spectator) **before** starting any new implementation cycle. The panel re-scores
the current build, files new issues, and re-prioritizes the backlog. Panels are
dispatched as parallel subagent fan-outs (`delegate_task`) and collected into a
dossier under `C:/tmp/pt/dossier_<n>.md`. Findings become the next cycle's
backlog; scores are tracked across cycles (Cycle-4 → Cycle-7 history lives in
issue comments and the `C:/tmp/pt/` dossiers).

### Gate telemetry discipline (from #243/#250)

The leveled-balance gate emits boss distance-band occupancy (adjacent / mid /
far) and player damage-taken per tier. When a combat change claims to add
"menace" or "threat," the band telemetry must actually move — a claim without a
measurable band-share shift is unverified. #250 added cause attribution
(approach vs stance vs player-forced) so band transitions are falsifiable.

## CI / container pipeline

The workflow files are written by hand. devlib stopped generating them
(devlib#490); the shared shape now lives in
[shikanime-labs/template](https://github.com/shikanime-labs/template). Actions
are pinned by commit, and Renovate bumps the pins.

- **Integration** is the only workflow that runs on pull requests. It calls
  every other one below.
- **Nix** is a verbatim copy of the org file. It runs `nix flake check`, then
  builds every flake package. Change it in the template, not here.
- **Skaffold** builds and pushes `ghcr.io/shikanime-studio/hakurei/hakurei-server`
  with wharf on `main` and tags. Pull requests only render the manifests. It
  frees disk space with `purge-level: cleave`, because deeper levels remove the
  emulator that the arm64 build needs.
- **Release** runs Nix and Skaffold on `main`, and cuts a GitHub Release on
  `vX.Y.Z` tags.
- **App** and **Test** are specific to Hakurei. App builds the client and its
  launcher on Windows, macOS and Linux, and packs them with the installers. Test
  runs `cargo test` against Postgres.
- On `main` and tags, Release puts App's builds, `packs` and
  `hakurei-app/assets/content` on top of the download server's image, as
  `ghcr.io/shikanime-studio/hakurei/hakurei-downloads`. It skips App while the
  sources of the client have not changed since a build (ADR-0018).

## Commit / PR hygiene

- Plain-text capitalized title, no conventional-commit prefix.
- Wrap Markdown at 80 cols.
- Signed commits (SSH key registered as GitHub signing key).
- 1 logical change per PR; split follow-up fixes into their own PRs (e.g. #240
  grant fix + #242 inversion clamp were separate).
- Self-review + self-merge authorized on verbal `lgtm` (sks-land `--admin`).

## How a frontier AI picks up work

1. `gh issue list --repo shikanime-studio/hakurei --label priority:p1 --label effort:S`
   (low-effort, high-priority = safest autonomous win).
2. Sort by `priority:` (p0 → p3) then `effort:` (S → XL).
3. Respect the gate (step 6) and the panel-before-cycle directive.
4. Read the issue's dossier reference before implementing — panel scores are the
   evidence base.
