# hakurei-gameserver-operator

Runs clusters of servers made with the
[hakurei-gameserver](../hakurei-gameserver) SDK on Kubernetes. It is part of the
SDK's offer and knows no more about Hakurei than the SDK does: any game built on
it can be run this way. ADR-0019 records why it exists and what it leaves to
others.

You describe a `GameCluster`, and the operator keeps it so:

```yaml
apiVersion: gameserver.shikanime.studio/v1alpha1
kind: GameCluster
metadata:
  name: hakurei
spec:
  servers:
    min: 2 # The game outlives one server.
    max: 6
    roomsEach: 500 # Above this average, one more server starts.
  template:
    spec:
      containers:
        - name: server # The container that runs the game has this name.
          image: ghcr.io/shikanime-studio/hakurei/hakurei-server:latest
          env:
            - name: DATABASE_URL
              valueFrom:
                secretKeyRef:
                  name: hakurei-postgres
                  key: uri
```

```console
$ kubectl get gameclusters
NAME      SERVERS   READY   ROOMS   SETTLED   AGE
hakurei   3         3       1204    Settled   4d
```

## What it does

- **Fills in the template.** The address where the other servers reach each one,
  the probes, the ports, and spreading over machines. What the template says
  itself always wins.
- **Makes the Service** `<name>`, on the port that `spec.port` names (50051), and
  a disruption budget, so that draining machines stops one server at a time.
- **Starts one server first.** The others follow once it says that it can share
  its rooms. Servers without a database cannot, and several of them would split
  the game, so then it stays at one.
- **Adds servers at once** when the rooms need more than there are, and takes one
  away after five minutes in which one less would have been at most 80% full.
- **Takes none away** while the cluster is unsettled.
- **Updates one server at a time.** The new one takes over its share of the rooms
  before an old one stops.

Rooms are those in memory, so a room that nobody uses counts for another half
hour. Which server owns which room is not the operator's business: the servers
settle that among themselves (ADR-0011), and they go on without the operator.

## What it tells

| Condition  | Reason     | Meaning                                                 |
| ---------- | ---------- | ------------------------------------------------------- |
| `Accepted` | `Accepted` | Kubernetes took the template                            |
|            | `Refused`  | It did not; the message says why. Servers stay as they were |
| `Settled`  | `Settled`  | Every server runs and sees all the others               |
|            | `Changing` | Servers are starting or stopping, or are not ready      |
|            | `Silent`   | Some servers do not answer the operator                 |
|            | `Divided`  | The servers do not all see each other in their database |
|            | `Alone`    | They have no database to share rooms through            |

`kubectl wait --for=condition=Settled gamecluster/hakurei` waits until it is up.

## Install

```sh
kubectl apply --server-side -k manifests/operator
```

It may read pods and write Deployments, Services and disruption budgets in every
namespace. It never reads Secrets. Its own logs, traces and metrics follow the
`OTEL_*` variables, as in every server of the SDK.

## What a server has to do

Serve through `hakurei_gameserver::serve`, and pass `GAMESERVER_NODE_URL` to
`Cluster::new`. With `GAMESERVER_STATUS_ADDR` set, `serve` also answers the
operator on `/status`. That port, 50052, needs no sign-in. It is not in the
Service; let only the operator reach it if other pods are not trusted.

## Not in here

- **The database.** Use an operator made for it, such as CloudNativePG.
- **Routes from outside, and secrets.** They differ from one cluster to the next.
- **Taking over a Deployment** that something else made. Delete that one first,
  or choose another name.
- **IPv6-only clusters.** The servers' addresses are written for IPv4.
