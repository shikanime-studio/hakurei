//! The `GameCluster` resource: what somebody asks for, and what they got.

use k8s_openapi::apimachinery::pkg::apis::meta::v1::{Condition, Time};
use kube::{CustomResource, KubeSchema};
use schemars::{Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Servers of one game that share its rooms.
#[derive(CustomResource, KubeSchema, Clone, Debug, Serialize, Deserialize)]
#[kube(
    group = "gameserver.shikanime.studio",
    version = "v1alpha1",
    kind = "GameCluster",
    plural = "gameclusters",
    shortname = "gc",
    namespaced,
    status = "GameClusterStatus",
    // The name becomes a label's value and the name of a Service.
    validation = Rule::new("self.metadata.name.matches('^[a-z]([-a-z0-9]{0,61}[a-z0-9])?$')")
        .message("the name must be a valid name for a Service"),
    printcolumn = r#"{"name":"Servers","type":"integer","jsonPath":".status.servers"}"#,
    printcolumn = r#"{"name":"Ready","type":"integer","jsonPath":".status.readyServers"}"#,
    printcolumn = r#"{"name":"Rooms","type":"integer","jsonPath":".status.rooms"}"#,
    printcolumn = r#"{"name":"Settled","type":"string","jsonPath":".status.conditions[?(@.type=='Settled')].reason"}"#,
    printcolumn = r#"{"name":"Age","type":"date","jsonPath":".metadata.creationTimestamp"}"#
)]
#[serde(rename_all = "camelCase")]
pub struct GameClusterSpec {
    /// How many servers to run.
    #[serde(default)]
    pub servers: Servers,
    /// The port on which the game serves gRPC.
    #[serde(default = "default_port")]
    #[schemars(range(min = 1, max = 65535))]
    pub port: i32,
    /// A pod template, as in a Deployment. The container named `server` runs the
    /// game. The operator adds what every game server needs, and leaves alone
    /// what the template already says.
    #[schemars(schema_with = "anything")]
    pub template: Value,
}

fn default_port() -> i32 {
    50051
}

#[derive(KubeSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[x_kube(
    validation = Rule::new("!has(self.max) || self.max >= self.min")
        .message("max must not be below min"),
    validation = Rule::new("!has(self.max) || self.max == self.min || has(self.roomsEach)")
        .message("roomsEach is needed to choose between min and max")
)]
pub struct Servers {
    /// The fewest servers. With two or more, the game outlives one of them.
    #[serde(default = "one")]
    #[schemars(range(min = 1))]
    pub min: i32,
    /// The most servers. The same as `min` when left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub max: Option<i32>,
    /// How many rooms one server should hold. The operator adds servers when
    /// they hold more on average.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub rooms_each: Option<i32>,
}

fn one() -> i32 {
    1
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            min: one(),
            max: None,
            rooms_each: None,
        }
    }
}

/// The full schema of a pod is far larger than everything else here, and the API
/// server checks the Deployment made from it anyway.
fn anything(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "object", "x-kubernetes-preserve-unknown-fields": true })
}

#[derive(KubeSchema, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameClusterStatus {
    /// The generation of the spec that this status is about.
    #[serde(default)]
    pub observed_generation: i64,
    /// How many servers the operator asks for at the moment.
    #[serde(default)]
    pub servers: i32,
    /// How many of them take players.
    #[serde(default)]
    pub ready_servers: i32,
    /// The rooms on all servers that answered.
    #[serde(default)]
    pub rooms: i64,
    /// Since when one server less would have been enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_since: Option<Time>,
    /// `Accepted`: Kubernetes took the template. `Settled`: every server runs and
    /// knows all the others.
    #[serde(default)]
    pub conditions: Vec<Condition>,
}
