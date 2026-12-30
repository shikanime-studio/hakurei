//! Makes Kubernetes match the `GameCluster` resources, again and again.

use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use k8s_openapi::api::apps::v1::Deployment;
use k8s_openapi::api::core::v1::{Pod, Service};
use k8s_openapi::api::policy::v1::PodDisruptionBudget;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::{Condition, OwnerReference, Time};
use k8s_openapi::jiff::Timestamp;
use kube::api::{Api, ListParams, Patch, PatchParams};
use kube::core::NamespaceResourceScope;
use kube::runtime::controller::{Action, Controller};
use kube::runtime::{WatchStreamExt as _, predicates, reflector, watcher};
use kube::{Client, Resource, ResourceExt as _};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::GameCluster;
use crate::ask::{ask, is_ready, is_running};
use crate::objects::{CLUSTER_LABEL, Objects, STATUS_PORT, objects};
use crate::resource::GameClusterStatus;
use crate::scale::{Decision, Seen, Settled, decide};

/// Owner of the fields that the operator sets.
const MANAGER: &str = "hakurei-gameserver-operator";
/// How often the servers are asked, when nothing else happens.
const ROUND: Duration = Duration::from_secs(10);
/// Pause after Kubernetes itself failed.
const RETRY: Duration = Duration::from_secs(5);

struct Context {
    client: Client,
    http: reqwest::Client,
}

/// Look after every cluster until the process is asked to stop. The servers go on
/// without the operator.
pub async fn run(client: Client) -> anyhow::Result<()> {
    let clusters = Api::<GameCluster>::all(client.clone());
    // Says at once that the resource or the rights are missing.
    clusters.list(&ListParams::default().limit(1)).await?;
    let (reader, writer) = reflector::store();
    // Only a new spec counts. The status changes with every room, and it is
    // written here.
    let changed = watcher(clusters, watcher::Config::default())
        .default_backoff()
        .reflect(writer)
        .applied_objects()
        .predicate_filter(predicates::generation, Default::default());
    let ours = watcher::Config::default().labels(CLUSTER_LABEL);
    let context = Context {
        client: client.clone(),
        // The servers are in this cluster, never behind a proxy.
        http: reqwest::Client::builder().no_proxy().build()?,
    };
    tracing::info!("looking after the game clusters");
    Controller::for_stream(changed, reader)
        .owns(Api::<Deployment>::all(client.clone()), ours.clone())
        .owns(Api::<Service>::all(client.clone()), ours.clone())
        .owns(Api::<PodDisruptionBudget>::all(client), ours)
        .shutdown_on_signal()
        .run(reconcile, failed, Arc::new(context))
        .for_each(|_| async {})
        .await;
    Ok(())
}

fn failed(cluster: Arc<GameCluster>, error: &kube::Error, _: Arc<Context>) -> Action {
    tracing::warn!(cluster = cluster.name_any(), %error, "trying again soon");
    Action::requeue(RETRY)
}

async fn reconcile(cluster: Arc<GameCluster>, context: Arc<Context>) -> kube::Result<Action> {
    // Kubernetes deletes what belongs to it.
    if cluster.metadata.deletion_timestamp.is_some() {
        return Ok(Action::await_change());
    }
    let name = cluster.name_any();
    let namespace = cluster.namespace().unwrap_or_default();
    let client = &context.client;
    let deployments = Api::<Deployment>::namespaced(client.clone(), &namespace);
    let pods = Api::<Pod>::namespaced(client.clone(), &namespace);

    let deployment = deployments.get_opt(&name).await?;
    let selector = ListParams::default().labels(&format!("{CLUSTER_LABEL}={name}"));
    let mut pods = pods.list(&selector).await?.items;
    pods.retain(is_running);
    let told = ask(&context.http, &pods, STATUS_PORT).await;
    let seen = Seen {
        asked_for: deployment.and_then(|d| d.spec?.replicas),
        running: pods.len(),
        ready: pods.iter().filter(|p| is_ready(p)).count(),
        told: &told,
    };
    let old = cluster.status.clone().unwrap_or_default();
    let quiet_since = old.quiet_since.as_ref().map(|t| t.0);
    let decision = decide(&cluster.spec.servers, &seen, quiet_since, now());
    let refused = match objects(&cluster, decision.servers) {
        Ok(objects) => apply_all(client, &cluster, &objects).await?,
        Err(e) => Some(e),
    };
    match &refused {
        Some(why) => tracing::warn!(cluster = name, why, "refused"),
        None if seen.asked_for != Some(decision.servers) => {
            let (from, to, rooms) = (seen.asked_for, decision.servers, decision.rooms);
            tracing::info!(
                cluster = name,
                ?from,
                to,
                rooms,
                "changed the number of servers"
            );
        }
        None => {}
    }
    let status = status(&cluster, &old, decision, seen.ready, refused);
    if status != old {
        let patch = json!({
            "apiVersion": GameCluster::api_version(&()),
            "kind": GameCluster::kind(&()),
            "status": status,
        });
        let clusters = Api::<GameCluster>::namespaced(client.clone(), &namespace);
        let params = PatchParams::apply(MANAGER).force();
        clusters
            .patch_status(&name, &params, &Patch::Apply(patch))
            .await?;
    }
    Ok(Action::requeue(ROUND))
}

/// Returns why the cluster cannot be as its resource asks, if so. It is tried
/// again in the next round.
async fn apply_all(
    client: &Client,
    cluster: &GameCluster,
    objects: &Objects,
) -> kube::Result<Option<String>> {
    let Objects {
        deployment,
        service,
        budget,
    } = objects;
    let apply = async {
        // All of them first, so that nothing starts next to somebody else's.
        check_owner::<Service>(client, cluster).await?;
        check_owner::<PodDisruptionBudget>(client, cluster).await?;
        check_owner::<Deployment>(client, cluster).await?;
        apply(client, cluster, service).await?;
        apply(client, cluster, budget).await?;
        apply(client, cluster, deployment).await
    };
    match apply.await {
        Ok(()) => Ok(None),
        Err(Refusal::Taken(kind)) => Ok(Some(format!(
            "there is already a {kind} of this name that does not belong to this cluster"
        ))),
        // Mostly a mistake in the template. The code does not tell: a quantity
        // that makes no sense, for one, is an internal error to Kubernetes.
        Err(Refusal::Failed(kube::Error::Api(e))) => Ok(Some(e.message.clone())),
        Err(Refusal::Failed(e)) => Err(e),
    }
}

enum Refusal {
    /// Somebody else has an object of this kind and name.
    Taken(String),
    Failed(kube::Error),
}

impl From<kube::Error> for Refusal {
    fn from(error: kube::Error) -> Self {
        Self::Failed(error)
    }
}

fn api<K>(client: &Client, cluster: &GameCluster) -> Api<K>
where
    K: Resource<Scope = NamespaceResourceScope, DynamicType = ()>,
{
    Api::namespaced(client.clone(), &cluster.namespace().unwrap_or_default())
}

async fn check_owner<K>(client: &Client, cluster: &GameCluster) -> Result<(), Refusal>
where
    K: Resource<Scope = NamespaceResourceScope, DynamicType = ()>,
    K: Clone + Debug + DeserializeOwned,
{
    let there = api::<K>(client, cluster)
        .get_metadata_opt(&cluster.name_any())
        .await?;
    let ours = |o: &OwnerReference| {
        o.controller == Some(true) && Some(&o.uid) == cluster.metadata.uid.as_ref()
    };
    match there {
        Some(there) if !there.owner_references().iter().any(ours) => {
            Err(Refusal::Taken(K::kind(&()).into_owned()))
        }
        _ => Ok(()),
    }
}

async fn apply<K>(client: &Client, cluster: &GameCluster, object: &K) -> Result<(), Refusal>
where
    K: Resource<Scope = NamespaceResourceScope, DynamicType = ()>,
    K: Clone + Debug + Serialize + DeserializeOwned,
{
    let params = PatchParams::apply(MANAGER).force();
    let patch = Patch::Apply(object);
    api::<K>(client, cluster)
        .patch(&cluster.name_any(), &params, &patch)
        .await?;
    Ok(())
}

fn status(
    cluster: &GameCluster,
    old: &GameClusterStatus,
    decision: Decision,
    ready: usize,
    refused: Option<String>,
) -> GameClusterStatus {
    let generation = cluster.metadata.generation;
    let condition = |type_: &str, ok: bool, reason: &str, message: String| {
        let status = if ok { "True" } else { "False" };
        let before = old
            .conditions
            .iter()
            .find(|c| c.type_ == type_ && c.status == status);
        Condition {
            type_: type_.into(),
            status: status.into(),
            reason: reason.into(),
            message,
            observed_generation: generation,
            // It says since when the answer is what it is.
            last_transition_time: before
                .map_or_else(|| Time(now()), |c| c.last_transition_time.clone()),
        }
    };
    let settled = decision.settled;
    GameClusterStatus {
        observed_generation: generation.unwrap_or_default(),
        servers: decision.servers,
        ready_servers: ready as i32,
        rooms: decision.rooms,
        quiet_since: decision.quiet_since.map(Time),
        conditions: vec![
            match refused {
                None => condition("Accepted", true, "Accepted", "Kubernetes took it".into()),
                Some(why) => condition("Accepted", false, "Refused", why),
            },
            condition(
                "Settled",
                settled == Settled::Yes,
                settled.reason(),
                settled.message().into(),
            ),
        ],
    }
}

/// Kubernetes keeps whole seconds, and the status must read back as written.
fn now() -> Timestamp {
    Timestamp::from_second(Timestamp::now().as_second()).expect("a valid time")
}
