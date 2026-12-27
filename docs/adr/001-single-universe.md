# ADR-001: Single-universe architecture

Status: Accepted, amended 2026-12-27

Date: 2026-07-20

## Context

The product _is_ "single universe" (Gensokyo: one shared game world). Parallel
worlds add cross-world consistency complexity with no product gain.

The first version of this decision also ruled out sharding, so that one process
held the whole world. That tied the player count to the size of one machine, and
a restart stopped the game for everyone.

## Decision

Run one shared Gensokyo: one overworld and one set of accounts. Any number of
nodes may run it, with exactly one owner for each battle, player and zone at any
moment. No parallel worlds: a player never chooses a server, and any two players
can meet.

## Consequences

- State stays consistent because each part of it has a single owner. Ownership
  has to be enforced where state is saved, so that a node that wrongly believes
  it is the owner cannot write.
- Adding a node adds capacity, because the new node takes over a share of the
  battles, players and zones.
- One battle still runs on one node. That caps the size of a battle, not the
  number of battles.
- The nodes share one database, which becomes the next ceiling.
