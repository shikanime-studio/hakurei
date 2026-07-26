# ADR-002: Dofus as mechanical baseline

Status: Accepted

Date: 2026-07-20

## Context

Combat mechanics are unspecified and risky to invent from scratch.

## Decision

Use Dofus as the mechanical baseline: turn-based tactical combat on an isometric
grid with an AP/MP economy. Touhou reskins classes, spells, and factions. Do not
invent a new combat model.

## Consequences

Spell/character design is constrained to the Dofus loop. The pure
`step(state, command) -> (state, events)` seam is the one testable invariant
(ADR-003 wiring must not break it).
