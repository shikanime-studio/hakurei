//! Asks the servers how they are.

use std::time::Duration;

use futures::future::join_all;
use hakurei_gameserver::status::{STATUS_PATH, Status};
use k8s_openapi::api::core::v1::Pod;

/// Longest wait for a server. A healthy one answers from memory.
const ANSWER_FOR: Duration = Duration::from_secs(2);

/// Whether the pod's server should be there: it runs, and is not told to stop.
pub fn is_running(pod: &Pod) -> bool {
    let phase = pod.status.as_ref().and_then(|s| s.phase.as_deref());
    pod.metadata.deletion_timestamp.is_none() && phase == Some("Running")
}

pub fn is_ready(pod: &Pod) -> bool {
    let conditions = pod.status.as_ref().and_then(|s| s.conditions.as_ref());
    let ready = |c: &&k8s_openapi::api::core::v1::PodCondition| c.type_ == "Ready";
    let ready = conditions.and_then(|c| c.iter().find(ready));
    ready.is_some_and(|c| c.status == "True")
}

/// The statuses of the pods that answer on `port`.
pub async fn ask(http: &reqwest::Client, pods: &[Pod], port: u16) -> Vec<Status> {
    let one = async |pod: &Pod| {
        let ip = pod.status.as_ref()?.pod_ip.as_ref()?;
        let url = format!("http://{ip}:{port}{STATUS_PATH}");
        let request = http.get(&url).timeout(ANSWER_FOR).send();
        let answer = async { request.await?.error_for_status()?.json().await };
        answer
            .await
            .inspect_err(|e| tracing::debug!(error = %e, "a server did not answer"))
            .ok()
    };
    join_all(pods.iter().map(one))
        .await
        .into_iter()
        .flatten()
        .collect()
}
