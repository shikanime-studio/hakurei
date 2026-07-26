# ADR-001: Single-universe architecture

Status: Accepted

Date: 2026-07-20

## Context

The product _is_ "single universe" (Gensokyo: one shared game world). Parallel
worlds or sharding add cross-shard consistency complexity with no product gain.

## Decision

Run one shared authoritative world simulation. No sharding or parallel worlds.

## Consequences

- State stays consistent by construction.
- Ceiling: a single sim caps concurrency. Upgrade path is zone-based sharding
  (`ponytail:` decide later only if load demands).
