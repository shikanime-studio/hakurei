# ADR-000: Bootstrapping from devlib

Status: Accepted

Date: 2026-07-20

## Context

The project needs a reproducible developer environment and a single issue
tracker.

## Decision

Bootstrap from `shikanime-studio/devlib` `default` template. Use GitHub Issues
as the tracker. Target Rust edition 2024.

## Consequences

All tooling and CI assume the devlib/devenv layout and the ghstack PR workflow
(`1 commit == 1 PR`, never `gh pr merge`).
