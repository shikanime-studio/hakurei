# ADR-0019: An operator for game server clusters

Status: Proposed

Date: 2026-12-30

## Context

A cluster of game servers needs more than a Deployment says. Each server has to
know its own address, or it believes that it is alone and the game splits in two
(ADR-0011). Its probes, its grace period and the pace of an update have to match
how rooms move. And only the servers know how busy they are. All of this was
written by hand, once in this repository and once where the game is deployed.

None of it is about Hakurei. It belongs to the SDK (ADR-0015).

## Decision

The crate `hakurei-gameserver-operator` is a Kubernetes operator for a resource
called `GameCluster`. It comes with the SDK, the only other crate of the workspace
that it depends on.

**It works through a Deployment.** The operator writes the Deployment, the Service
and the disruption budget. Kubernetes keeps replacing failed pods and rolling out
updates, also while the operator is away.

**Servers still decide who owns a room.** The operator only decides how many
servers there are. If it is wrong or absent, no room is lost.

**Servers tell it how they are.** The SDK answers on a port of its own with the
rooms in memory and the servers it sees. The operator therefore needs neither the
database's password nor a metrics system, and can tell a cluster that agrees from
one that does not.

**It grows at once and shrinks slowly.** Too few servers slow the game for
everybody. Each server less moves rooms, so that waits for five quiet minutes and
a cluster that agrees, one server at a time.

**One server comes first.** It has to say that it can share its rooms before
others join it.

**The template is a pod template.** Everything a pod can do stays possible, and
tools that rewrite images in manifests find them. The operator fills in what is
missing.

## Alternatives

- **Manifests or a Helm chart, with a HorizontalPodAutoscaler.** Enough to scale by
  processor use. Scaling by rooms needs a metrics system and an adapter, and
  nothing would notice servers that do not see each other.
- **Agones.** It gives each match its own process, see ADR-0015.
- **A StatefulSet.** Its fixed names help servers that own a disk. These own
  nothing, and a StatefulSet cannot start a new server before an old one stops.
- **The operator assigns rooms to servers.** Then the game would stop with the
  operator, for something that Postgres already settles.
- **Scaling the servers from inside.** One of them would need rights in Kubernetes,
  next to the code that faces players.

## Consequences

- The limit of one Postgres stays (see `docs/design/scalability.md`). Beyond it,
  more servers do not help, so `max` should stay below it.
- `roomsEach` is a guess until it has been measured with real players.
- Open connections stay where they are when a server joins. It takes over rooms,
  not players.
- The resource is `v1alpha1`: it can change without a conversion.
- `HAKUREI_NODE_URL` still works for servers that run without the operator, which
  sets `GAMESERVER_NODE_URL`.
