//! Runs the operator against a real API server, whichever `kubectl` would use.
//! The servers' image does not exist, so they never start: what is tested is
//! whether Kubernetes agrees with everything that the operator sends.

use std::time::Duration;

use hakurei_gameserver_operator::{GameCluster, controller};
use k8s_openapi::api::apps::v1::Deployment;
use k8s_openapi::api::core::v1::{Namespace, Service};
use k8s_openapi::api::policy::v1::PodDisruptionBudget;
use k8s_openapi::apiextensions_apiserver::pkg::apis::apiextensions::v1::CustomResourceDefinition;
use kube::api::{Api, DeleteParams, Patch, PatchParams, PostParams};
use kube::runtime::{conditions, wait::await_condition};
use kube::{Client, CustomResourceExt as _};
use serde_json::{Value, json};

/// The file people install is the definition that this version prints.
#[test]
fn the_installed_definition_is_up_to_date() {
    let installed = include_str!("../../manifests/operator/crd.yaml");
    let installed: CustomResourceDefinition = serde_saphyr::from_str(installed).unwrap();
    assert!(
        installed == GameCluster::crd(),
        "run: cargo run -p hakurei-gameserver-operator -- crd > manifests/operator/crd.yaml"
    );
}

fn cluster(name: &str, spec: Value) -> GameCluster {
    serde_json::from_value(json!({
        "apiVersion": "gameserver.shikanime.studio/v1alpha1",
        "kind": "GameCluster",
        "metadata": { "name": name },
        "spec": spec,
    }))
    .unwrap()
}

fn template(memory: &str) -> Value {
    json!({ "spec": { "containers": [{
        "name": "server",
        "image": "game.invalid/server",
        "resources": { "limits": { "memory": memory } },
    }] } })
}

/// Wait until the operator says whether it accepts the current spec.
async fn accepted(clusters: &Api<GameCluster>, name: &str) -> (bool, String) {
    for _ in 0..150 {
        let cluster = clusters.get(name).await.unwrap();
        let conditions = cluster.status.unwrap_or_default().conditions;
        let accepted = conditions.into_iter().find(|c| {
            c.type_ == "Accepted" && c.observed_generation == cluster.metadata.generation
        });
        if let Some(accepted) = accepted {
            return (accepted.status == "True", accepted.message);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("the operator says nothing about {name}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a Kubernetes cluster"]
async fn kubernetes_agrees_with_the_operator() {
    let client = Client::try_default().await.expect("a cluster");
    let create = PostParams::default();
    let crds = Api::<CustomResourceDefinition>::all(client.clone());
    let definition = GameCluster::crd();
    let name = definition.metadata.name.clone().unwrap();
    let apply = PatchParams::apply("test").force();
    crds.patch(&name, &apply, &Patch::Apply(&definition))
        .await
        .unwrap();
    let there = conditions::is_crd_established();
    await_condition(crds, &name, there).await.unwrap();

    let namespace = format!("operator-test-{}", std::process::id());
    let namespaces = Api::<Namespace>::all(client.clone());
    let new = json!({ "metadata": { "name": namespace } });
    let new = serde_json::from_value(new).unwrap();
    namespaces.create(&create, &new).await.unwrap();
    let operator = tokio::spawn(controller::run(client.clone()));

    let clusters = Api::<GameCluster>::namespaced(client.clone(), &namespace);
    let deployments = Api::<Deployment>::namespaced(client.clone(), &namespace);
    let services = Api::<Service>::namespaced(client.clone(), &namespace);
    let budgets = Api::<PodDisruptionBudget>::namespaced(client.clone(), &namespace);

    // Kubernetes itself refuses numbers that make no sense.
    for servers in [
        json!({ "min": 0 }),
        json!({ "min": 3, "max": 2, "roomsEach": 9 }),
        json!({ "min": 1, "max": 2 }),
    ] {
        let spec = json!({ "servers": servers, "template": template("1Gi") });
        let refused = clusters.create(&create, &cluster("numbers", spec)).await;
        assert!(refused.is_err(), "{servers}");
    }

    let spec = json!({ "servers": { "min": 2 }, "template": template("1Gi") });
    clusters
        .create(&create, &cluster("game", spec))
        .await
        .unwrap();
    let (ok, why) = accepted(&clusters, "game").await;
    assert!(ok, "{why}");
    let made = deployments.get("game").await.unwrap().spec.unwrap();
    assert_eq!(made.replicas, Some(1), "the others wait for the first");
    services.get("game").await.unwrap();
    budgets.get("game").await.unwrap();

    // A mistake is reported, and the servers stay as they were.
    let mistake = json!({ "spec": { "template": template("a lot") } });
    let merge = PatchParams::default();
    clusters
        .patch("game", &merge, &Patch::Merge(mistake))
        .await
        .unwrap();
    let (ok, why) = accepted(&clusters, "game").await;
    assert!(!ok);
    assert!(why.contains("quantities"), "{why}");
    let still = deployments.get("game").await.unwrap().spec.unwrap();
    assert_eq!(still, made);

    // Somebody else's Service is left alone, and nothing starts beside it.
    let theirs = json!({ "metadata": { "name": "taken" }, "spec": { "ports": [{ "port": 1 }] } });
    let theirs = serde_json::from_value(theirs).unwrap();
    services.create(&create, &theirs).await.unwrap();
    let spec = json!({ "template": template("1Gi") });
    clusters
        .create(&create, &cluster("taken", spec))
        .await
        .unwrap();
    let (ok, why) = accepted(&clusters, "taken").await;
    assert!(!ok && why.contains("Service"), "{why}");
    assert!(deployments.get_opt("taken").await.unwrap().is_none());

    assert!(!operator.is_finished(), "the operator stopped");
    operator.abort();
    namespaces
        .delete(&namespace, &DeleteParams::default())
        .await
        .unwrap();
}
