//! The Kubernetes objects that make up a cluster.

use hakurei_gameserver::serve::READY;
use hakurei_gameserver::status::{NODE_URL, STATUS_ADDR};
use k8s_openapi::api::apps::v1::Deployment;
use k8s_openapi::api::core::v1::Service;
use k8s_openapi::api::policy::v1::PodDisruptionBudget;
use kube::{Resource as _, ResourceExt as _};
use serde_json::{Map, Value, json};

use crate::GameCluster;

/// On every pod of a cluster, with the cluster's name.
pub const CLUSTER_LABEL: &str = "gameserver.shikanime.studio/cluster";
/// The container of the template that runs the game.
pub const SERVER: &str = "server";
/// Where servers answer the operator. Not part of the Service.
pub const STATUS_PORT: u16 = 50052;

/// Everything but the number of servers follows from the resource alone.
pub struct Objects {
    pub deployment: Deployment,
    pub service: Service,
    pub budget: PodDisruptionBudget,
}

pub fn objects(cluster: &GameCluster, servers: i32) -> Result<Objects, String> {
    let name = cluster.name_any();
    let owner = cluster.controller_owner_ref(&());
    let owner = owner.ok_or("the cluster is not saved yet")?;
    let labels = json!({
        "app.kubernetes.io/instance": name,
        "app.kubernetes.io/managed-by": "hakurei-gameserver-operator",
        CLUSTER_LABEL: name,
    });
    let selector = json!({ CLUSTER_LABEL: name });
    let metadata = json!({
        "labels": labels,
        "name": name,
        "namespace": cluster.namespace(),
        "ownerReferences": [owner],
    });
    let port = cluster.spec.port;
    let deployment = json!({
        "metadata": metadata,
        "spec": {
            "replicas": servers,
            "selector": { "matchLabels": selector },
            // A new server takes over its share of the rooms before an old one
            // stops.
            "strategy": {
                "type": "RollingUpdate",
                "rollingUpdate": { "maxSurge": 1, "maxUnavailable": 0 },
            },
            // As long as a lease (ADR-0011), so that the others know it.
            "minReadySeconds": 5,
            "template": template(cluster, &labels, &selector)?,
        },
    });
    let service = json!({
        "metadata": metadata,
        "spec": {
            "ports": [{
                "name": "grpc",
                "appProtocol": "kubernetes.io/h2c",
                "port": port,
                "targetPort": port,
            }],
            "selector": selector,
        },
    });
    // The others need a moment to take over the rooms of one that stops.
    let budget = json!({
        "metadata": metadata,
        "spec": {
            "maxUnavailable": 1,
            "selector": { "matchLabels": selector },
        },
    });
    let bad = |e: serde_json::Error| format!("template: {e}");
    Ok(Objects {
        deployment: serde_json::from_value(deployment).map_err(bad)?,
        service: serde_json::from_value(service).map_err(bad)?,
        budget: serde_json::from_value(budget).map_err(bad)?,
    })
}

/// The template of the resource, with what a game server needs filled in.
fn template(cluster: &GameCluster, labels: &Value, selector: &Value) -> Result<Value, String> {
    let port = cluster.spec.port;
    if port == i32::from(STATUS_PORT) {
        return Err(format!(
            "port {STATUS_PORT} is taken by the servers' status"
        ));
    }
    let mut template = cluster.spec.template.clone();
    let containers = template
        .pointer_mut("/spec/containers")
        .and_then(Value::as_array_mut)
        .ok_or("template.spec.containers is missing")?;
    let server = containers
        .iter_mut()
        .find(|c| c["name"] == SERVER)
        .ok_or_else(|| format!("template has no container named {SERVER:?}"))?;

    // `$(POD_IP)` only works after `POD_IP`, so these come first.
    let ours = [
        json!({
            "name": "POD_IP",
            "valueFrom": { "fieldRef": { "fieldPath": "status.podIP" } },
        }),
        json!({ "name": NODE_URL, "value": format!("http://$(POD_IP):{port}") }),
        json!({ "name": STATUS_ADDR, "value": format!("0.0.0.0:{STATUS_PORT}") }),
    ];
    prepend(server, "env", ours, "name")?;
    let ports = [
        json!({ "name": "grpc", "containerPort": port }),
        json!({ "name": "status", "containerPort": STATUS_PORT }),
    ];
    prepend(server, "ports", ports, "containerPort")?;
    let probes = json!({
        "livenessProbe": {
            "grpc": { "port": port },
            "periodSeconds": 10,
            "timeoutSeconds": 3,
        },
        // Not ready while it cannot use its database, or is about to stop.
        "readinessProbe": {
            "failureThreshold": 2,
            "grpc": { "port": port, "service": READY },
            "periodSeconds": 3,
            "timeoutSeconds": 3,
        },
        // It waits up to a minute for its database.
        "startupProbe": {
            "failureThreshold": 30,
            "grpc": { "port": port },
            "periodSeconds": 3,
            "timeoutSeconds": 3,
        },
    });
    for (name, probe) in probes.as_object().expect("an object") {
        // Whole, because a probe can only have one kind of check.
        server
            .as_object_mut()
            .expect("it has a name")
            .entry(name)
            .or_insert(probe.clone());
    }

    let defaults = json!({
        "metadata": { "labels": labels },
        "spec": {
            "automountServiceAccountToken": false,
            // Kubernetes would otherwise set variables such as FLAGD_PORT for
            // every Service, which a server reads as settings.
            "enableServiceLinks": false,
            "topologySpreadConstraints": [{
                "labelSelector": { "matchLabels": selector },
                "maxSkew": 1,
                "topologyKey": "kubernetes.io/hostname",
                "whenUnsatisfiable": "ScheduleAnyway",
            }],
        },
    });
    fill_in(&mut template, &defaults);
    // The Service and the operator find the servers by it.
    template["metadata"]["labels"][CLUSTER_LABEL] = selector[CLUSTER_LABEL].clone();
    Ok(template)
}

/// Put `ours` at the start of the list `field`, except those that it already
/// has, going by `key`.
fn prepend<const N: usize>(
    container: &mut Value,
    field: &str,
    ours: [Value; N],
    key: &str,
) -> Result<(), String> {
    let theirs = container.as_object_mut().expect("it has a name");
    let theirs = theirs.entry(field).or_insert_with(|| json!([]));
    let theirs = theirs.as_array_mut();
    let theirs = theirs.ok_or_else(|| format!("{field} of container {SERVER:?} is not a list"))?;
    let missing = |item: &Value| theirs.iter().all(|t| t[key] != item[key]);
    let missing: Vec<_> = ours.into_iter().filter(missing).collect();
    theirs.splice(0..0, missing);
    Ok(())
}

/// Copy the fields of `defaults` that `value` does not have.
fn fill_in(value: &mut Value, defaults: &Value) {
    let Value::Object(defaults) = defaults else {
        return;
    };
    if value.is_null() {
        *value = Value::Object(Map::new());
    }
    let Value::Object(value) = value else {
        return;
    };
    for (name, default) in defaults {
        match value.get_mut(name) {
            Some(field) => fill_in(field, default),
            None => {
                value.insert(name.clone(), default.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cluster(template: Value) -> GameCluster {
        serde_json::from_value(json!({
            "apiVersion": "gameserver.shikanime.studio/v1alpha1",
            "kind": "GameCluster",
            "metadata": { "name": "gensokyo", "namespace": "games", "uid": "u" },
            "spec": { "template": template },
        }))
        .unwrap()
    }

    fn deployment(template: Value) -> Value {
        let objects = objects(&cluster(template), 2).unwrap();
        serde_json::to_value(objects.deployment).unwrap()
    }

    #[test]
    fn a_short_template_becomes_a_complete_server() {
        let made = deployment(json!({
            "spec": { "containers": [
                { "name": "proxy", "image": "p" },
                { "name": "server", "image": "i", "env": [{ "name": "A", "value": "$(POD_IP)" }] },
            ] },
        }));
        let spec = &made["spec"]["template"]["spec"];
        let server = &spec["containers"][1];
        let names: Vec<_> = server["env"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["name"])
            .collect();
        assert_eq!(names, ["POD_IP", NODE_URL, STATUS_ADDR, "A"]);
        assert_eq!(server["env"][1]["value"], "http://$(POD_IP):50051");
        assert_eq!(server["readinessProbe"]["grpc"]["service"], "ready");
        assert_eq!(server["ports"][0]["containerPort"], 50051);
        assert_eq!(spec["enableServiceLinks"], false);
        assert!(
            spec["containers"][0].get("env").is_none(),
            "others stay as they are"
        );
        assert_eq!(
            made["spec"]["template"]["metadata"]["labels"][CLUSTER_LABEL],
            "gensokyo"
        );
        assert_eq!(made["metadata"]["ownerReferences"][0]["controller"], true);
    }

    #[test]
    fn the_template_has_the_last_word_except_on_its_cluster() {
        let made = deployment(json!({
            "metadata": { "labels": { CLUSTER_LABEL: "other", "team": "a" } },
            "spec": {
                "enableServiceLinks": true,
                "topologySpreadConstraints": [],
                "containers": [{
                    "name": "server",
                    "image": "i",
                    "env": [{ "name": NODE_URL, "value": "http://me:1" }],
                    "livenessProbe": { "httpGet": { "port": 80 } },
                    "ports": [{ "name": "game", "containerPort": 50051 }],
                }],
            },
        }));
        let template = &made["spec"]["template"];
        assert_eq!(template["metadata"]["labels"][CLUSTER_LABEL], "gensokyo");
        assert_eq!(template["metadata"]["labels"]["team"], "a");
        assert_eq!(template["spec"]["enableServiceLinks"], true);
        assert_eq!(template["spec"]["topologySpreadConstraints"], json!([]));
        let server = &template["spec"]["containers"][0];
        assert_eq!(server["env"].as_array().unwrap().len(), 3);
        assert!(server["livenessProbe"].get("grpc").is_none());
        assert_eq!(server["ports"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_template_without_a_server_is_refused() {
        for template in [
            json!({}),
            json!({ "spec": { "containers": [{ "name": "game" }] } }),
            json!({ "spec": { "containers": [{ "name": "server", "env": 1 }] } }),
            json!({ "spec": { "containers": [{ "name": "server", "image": 1 }] } }),
        ] {
            assert!(
                objects(&cluster(template.clone()), 1).is_err(),
                "{template}"
            );
        }
    }
}
