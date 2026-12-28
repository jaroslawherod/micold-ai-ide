//! How the daemon's container of an instance's pod ended last, and how often it started again
//! (#2996, FR-002, FR-005): read from the pod by the listener, which alone sees pods, and kept in
//! the instance's status after the pod is gone.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::spec::memory_bytes;

/// Why a container ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum EndReason {
    /// The kernel killed it for want of memory.
    OutOfMemory,
    /// It ended with an error by itself.
    Error,
    /// The cluster evicted its pod.
    Evicted,
    /// Anything else: an end without an error, or one that somebody asked for.
    Other,
}

/// The last end of the container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Termination {
    /// Why.
    pub reason: EndReason,
    /// Its exit code, when the cluster told one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// When, RFC 3339.
    pub finished_at: String,
    /// The memory limit it ran with, a quantity.
    pub memory_limit: String,
    /// The memory request it ran with, when that is another one than the limit (#3110).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_request: Option<String>,
    /// Its pod was evicted because the node ran out of memory (#3110).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub for_memory: bool,
    /// Its pod.
    pub pod_name: String,
    /// The restarts of the container in that pod by then: the start this end explains.
    pub restart_count: u32,
}

/// The pod that `status.restarts` counted last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountedPod {
    /// Its name.
    pub name: String,
    /// The restarts of its container that are counted.
    pub restarts: u32,
    /// When it was made, in Unix seconds: only a pod made later follows it.
    pub created: u64,
}

/// The pod builder's name of the daemon's container.
const DAEMON: &str = "daemon";

fn daemon_in(list: &Value) -> Option<&Value> {
    list.as_array()?.iter().find(|c| c["name"] == DAEMON)
}

/// How often the container of the pod with this `status` started again.
#[must_use]
pub fn container_restarts(status: &Value) -> u32 {
    let restarts = daemon_in(&status["containerStatuses"]).and_then(|c| c["restartCount"].as_u64());
    restarts.map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX))
}

impl Termination {
    /// The last end in the pod `name`, if there was one. `deleting`: its deletion was asked for, so
    /// how it ends then is no error.
    #[must_use]
    pub fn of_pod(name: &str, spec: &Value, status: &Value, deleting: bool) -> Option<Self> {
        let container = daemon_in(&status["containerStatuses"]);
        let of = |key: &str| Some(&container?[key]["terminated"]).filter(|end| end.is_object());
        let (now, before) = (of("state"), of("lastState"));
        let evicted = status["reason"] == "Evicted";
        // The end before an eviction is another one, which was seen in its turn.
        let end = if evicted { now } else { now.or(before) };
        let exit_code = end.and_then(|end| i32::try_from(end["exitCode"].as_i64()?).ok());
        // The cluster says so also of a container that lost a process and ended otherwise later.
        let killed = exit_code == Some(137) && end.is_some_and(|end| end["reason"] == "OOMKilled");
        let reason = match exit_code {
            _ if evicted => EndReason::Evicted,
            _ if killed => EndReason::OutOfMemory,
            _ if end.is_none() => return None,
            // Its pod goes, or it has ended well.
            _ if deleting && now.is_some() => EndReason::Other,
            None | Some(0) => EndReason::Other,
            Some(_) => EndReason::Error,
        };
        let resources = daemon_in(&spec["containers"]).map(|c| &c["resources"]);
        let memory = |what: &str| resources.and_then(|r| r[what]["memory"].as_str());
        let limit = memory("limits");
        let request =
            memory("requests").filter(|r| memory_bytes(r) != limit.and_then(memory_bytes));
        let finished = end.and_then(|end| end["finishedAt"].as_str());
        let finished = if evicted {
            finished.max(ended_by(status))
        } else {
            finished.or_else(|| ended_by(status))
        };
        Some(Self {
            reason,
            exit_code,
            finished_at: finished?.to_owned(),
            memory_limit: limit.unwrap_or_default().to_owned(),
            memory_request: request.map(str::to_owned),
            for_memory: evicted && lacked_memory(status),
            pod_name: name.to_owned(),
            restart_count: container_restarts(status),
        })
    }

    /// The newer of `known` and `seen`; the known one when both are the same end.
    #[must_use]
    pub fn newest(known: Option<Self>, seen: Option<Self>) -> Option<Self> {
        let (Some(known), Some(seen)) = (&known, &seen) else {
            return seen.or(known);
        };
        let evicted = |end: &Self| end.reason == EndReason::Evicted;
        let same = evicted(known) && evicted(seen) && known.pod_name == seen.pod_name;
        // The cluster writes all its times in UTC with whole seconds, so their order is the text's.
        let at = |end: &Self| (end.finished_at.clone(), end.restart_count);
        let newer = !same && at(seen) > at(known);
        Some(if newer { seen } else { known }.clone())
    }
}

/// Whether the kubelet says of an evicted pod that its node lacked memory. The names of what a node
/// can lack stand in the first sentence; what the pod used comes after it.
fn lacked_memory(status: &Value) -> bool {
    let message = status["message"].as_str().unwrap_or_default();
    message.starts_with("The node was low on resource: memory.")
}

/// When a pod that is over had ended by, where its container does not say so.
fn ended_by(status: &Value) -> Option<&str> {
    let conditions = status["conditions"].as_array();
    let since = |kind: &str| {
        let of_kind = conditions?.iter().find(|c| c["type"] == kind)?;
        of_kind["lastTransitionTime"].as_str()
    };
    since("DisruptionTarget")
        .or_else(|| since("Ready"))
        .or_else(|| status["startTime"].as_str())
}

/// The restarts of an instance once its current pod is `pod` with `restarts` of its container:
/// `total` and the pod it `counted` last, before. A pod after the first counts as one too; an older
/// one, which lingers evicted, is counted already.
#[must_use]
pub fn count(
    total: Option<u32>,
    counted: Option<CountedPod>,
    pod: Option<CountedPod>,
) -> (Option<u32>, Option<CountedPod>) {
    let Some(pod) = pod else {
        return (total, counted);
    };
    let more = match counted {
        Some(counted) if counted.name == pod.name => pod.restarts.saturating_sub(counted.restarts),
        Some(counted) if counted.created >= pod.created => return (total, Some(counted)),
        Some(_) => pod.restarts.saturating_add(1),
        None => pod.restarts,
    };
    (Some(total.unwrap_or(0).saturating_add(more)), Some(pod))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec() -> Value {
        json!({"containers": [{"name": "daemon", "resources": {"limits": {"memory": "4Gi"}}}]})
    }

    fn container(state: Value, last: Value, restarts: u32) -> Value {
        json!({"phase": "Running", "startTime": "2026-12-25T09:00:00Z", "containerStatuses": [
            {"name": "beside", "restartCount": 9, "state": {}},
            {"name": "daemon", "state": state, "lastState": last, "restartCount": restarts}]})
    }

    fn terminated(reason: &str, code: i64, at: &str) -> Value {
        json!({"terminated": {"reason": reason, "exitCode": code, "finishedAt": at}})
    }

    const TEN: &str = "2026-12-25T10:00:00Z";

    fn end(status: &Value, deleting: bool) -> Option<(EndReason, Option<i32>, String, u32)> {
        let end = Termination::of_pod("w1-a", &spec(), status, deleting)?;
        assert_eq!(
            (end.memory_limit.as_str(), end.pod_name.as_str()),
            ("4Gi", "w1-a")
        );
        Some((
            end.reason,
            end.exit_code,
            end.finished_at,
            end.restart_count,
        ))
    }

    #[test]
    fn every_end_of_the_container_has_its_reason() {
        use EndReason::*;
        let ten = TEN.to_owned();
        let running = json!({"running": {}});
        for (said, code, reason) in [
            ("OOMKilled", 137, OutOfMemory),
            // One of its processes was, which its daemon counts.
            ("OOMKilled", 1, Error),
            ("OOMKilled", 0, Other),
            ("Error", 1, Error),
            ("StartError", 128, Error),
            ("Completed", 0, Other),
        ] {
            let last = terminated(said, code, TEN);
            let again = container(running.clone(), last.clone(), 2);
            let expected = Some((reason, Some(code as i32), ten.clone(), 2));
            assert_eq!(end(&again, false), expected, "{said}, running again");
            let down = container(last, json!({}), 2);
            assert_eq!(end(&down, false), expected, "{said}, not running yet");
        }
        assert_eq!(end(&container(running, json!({}), 0), false), None);
        assert_eq!(end(&json!({}), false), None);
    }

    #[test]
    fn an_end_that_was_asked_for_is_no_error_but_a_kill_for_memory_is_one() {
        let of = |said, code| container(terminated(said, code, TEN), json!({}), 0);
        let ten = TEN.to_owned();
        let asked = end(&of("Error", 143), true);
        assert_eq!(asked, Some((EndReason::Other, Some(143), ten.clone(), 0)));
        let killed = end(&of("OOMKilled", 137), true);
        assert_eq!(
            killed,
            Some((EndReason::OutOfMemory, Some(137), ten.clone(), 0))
        );
        // The kernel had killed one of its processes, and it went on: an ordinary stop.
        for code in [0, 143] {
            let stopped = end(&of("OOMKilled", code), true);
            let other = (EndReason::Other, Some(code as i32), ten.clone(), 0);
            assert_eq!(stopped, Some(other), "{code}");
        }
        // The end before that one was not asked for.
        let earlier = container(json!({"running": {}}), terminated("Error", 1, TEN), 1);
        assert_eq!(
            end(&earlier, true),
            Some((EndReason::Error, Some(1), ten, 1))
        );
    }

    #[test]
    fn an_evicted_pod_ended_when_the_cluster_said_so() {
        let mut status = json!({"phase": "Failed", "reason": "Evicted",
            "startTime": "2026-12-25T09:00:00Z"});
        let at = |status: &Value| end(status, false).unwrap();
        let nine = "2026-12-25T09:00:00Z".to_owned();
        assert_eq!(
            at(&status),
            (EndReason::Evicted, None, nine, 0),
            "nothing better"
        );
        status["conditions"] = json!([
            {"type": "Ready", "status": "False", "lastTransitionTime": "2026-12-25T09:30:00Z"},
            {"type": "DisruptionTarget", "status": "True", "lastTransitionTime": TEN}]);
        assert_eq!(at(&status).2, TEN);
        let killed = container(
            terminated("Error", 137, "2026-12-25T10:00:05Z"),
            json!({}),
            1,
        );
        status["containerStatuses"] = killed["containerStatuses"].clone();
        let later = "2026-12-25T10:00:05Z".to_owned();
        assert_eq!(at(&status), (EndReason::Evicted, Some(137), later, 1));
    }

    /// #3110 FR-018, research R5: the kubelet says in the status of the pod what the node lacked.
    #[test]
    fn only_an_eviction_for_want_of_memory_is_told_as_one() {
        let for_memory = |reason: &str, message: &str| {
            let status = json!({"phase": "Failed", "reason": reason, "message": message,
                "startTime": TEN, "containerStatuses": [{"name": "daemon", "restartCount": 0,
                    "state": {"terminated": {"reason": "Error", "exitCode": 137,
                        "finishedAt": TEN}}}]});
            let end = Termination::of_pod("w1-a", &spec(), &status, false).unwrap();
            (end.for_memory, json!(end).get("forMemory").cloned())
        };
        let memory = "The node was low on resource: memory. Threshold quantity: 100Mi, available: \
                      88764Ki. Container daemon was using 3456788Ki, request is 2Gi, has larger \
                      consumption of memory. ";
        assert_eq!(for_memory("Evicted", memory), (true, Some(json!(true))));
        for (reason, message) in [
            (
                "Evicted",
                "The node was low on resource: ephemeral-storage. Threshold quantity: 10Gi, \
                 available: 9Gi. Container daemon was using 12Gi, request is 0, has larger \
                 consumption of ephemeral-storage. ",
            ),
            (
                "Evicted",
                "Usage of EmptyDir volume \"tmp\" exceeds the limit \"1Gi\". ",
            ),
            ("Evicted", "The node had condition: [MemoryPressure]. "),
            ("Evicted", ""),
            // The word of another end.
            ("NodeLost", memory),
        ] {
            assert_eq!(for_memory(reason, message), (false, None), "{message}");
        }
    }

    #[test]
    fn the_request_of_the_pod_that_ended_is_kept_when_it_is_not_the_limit() {
        let status = container(terminated("OOMKilled", 137, TEN), json!({}), 1);
        let of = |resources: Value| {
            let spec = json!({"containers": [{"name": "daemon", "resources": resources}]});
            let end = Termination::of_pod("w1-a", &spec, &status, false).unwrap();
            (
                end.memory_limit.clone(),
                end.memory_request.clone(),
                json!(end),
            )
        };
        let (limit, request, said) =
            of(json!({"requests": {"memory": "2Gi"}, "limits": {"memory": "4Gi"}}));
        assert_eq!((limit.as_str(), request.as_deref()), ("4Gi", Some("2Gi")));
        assert_eq!(said["memoryRequest"], "2Gi");
        for equal in [
            json!({"requests": {"memory": "4096Mi"}, "limits": {"memory": "4Gi"}}),
            json!({"limits": {"memory": "4Gi"}}),
        ] {
            let (_, request, said) = of(equal);
            assert_eq!(request, None);
            assert!(said.get("memoryRequest").is_none(), "{said}");
        }
    }

    /// A pod in a crash loop is evicted: the eviction is a later end than the crash.
    #[test]
    fn an_eviction_after_a_crash_is_the_newer_end() {
        let crashed = terminated("Error", 1, "2026-12-25T09:50:00Z");
        for (state, last, code) in [
            (json!({"waiting": {}}), crashed.clone(), None),
            (crashed, json!({}), Some(1)),
        ] {
            let looping = container(state, last, 3);
            let of = |status: &Value| Termination::of_pod("w1-a", &spec(), status, false);
            let crash = of(&looping);
            assert_eq!(crash.as_ref().unwrap().reason, EndReason::Error);
            let mut status = looping.clone();
            status["reason"] = json!("Evicted");
            status["conditions"] = json!([
                {"type": "DisruptionTarget", "status": "True", "lastTransitionTime": TEN}]);
            let evicted = of(&status);
            let end = evicted.clone().unwrap();
            assert_eq!(
                (end.reason, end.exit_code, end.finished_at.as_str()),
                (EndReason::Evicted, code, TEN)
            );
            assert_eq!(Termination::newest(crash, evicted.clone()), evicted);
        }
    }

    #[test]
    fn the_newest_end_is_kept() {
        let end = |at: &str, restarts, reason, pod: &str| {
            Some(Termination {
                reason,
                exit_code: None,
                finished_at: at.to_owned(),
                memory_limit: "4Gi".into(),
                memory_request: None,
                for_memory: false,
                pod_name: pod.into(),
                restart_count: restarts,
            })
        };
        let killed = end(TEN, 0, EndReason::OutOfMemory, "a");
        let newest = Termination::newest;
        assert_eq!(newest(None, killed.clone()), killed);
        assert_eq!(newest(killed.clone(), None), killed);
        // Seen again while its pod goes: no other end.
        let again = end(TEN, 0, EndReason::Other, "a");
        assert_eq!(newest(killed.clone(), again), killed);
        // The container runs again, so the same end now explains a restart.
        let restarted = end(TEN, 1, EndReason::OutOfMemory, "a");
        assert_eq!(newest(killed.clone(), restarted.clone()), restarted);
        let older = end("2026-12-25T09:59:59Z", 3, EndReason::Error, "b");
        assert_eq!(newest(killed.clone(), older), killed);
        let later = end("2026-12-25T10:00:01Z", 0, EndReason::Error, "b");
        assert_eq!(newest(killed, later.clone()), later);
        // What an eviction is dated by may come in later: it is still one eviction.
        let evicted = end(TEN, 0, EndReason::Evicted, "a");
        let redated = end("2026-12-25T10:00:09Z", 0, EndReason::Evicted, "a");
        assert_eq!(newest(evicted.clone(), redated), evicted);
    }

    #[test]
    fn restarts_are_those_of_the_containers_and_the_pods_after_the_first() {
        let pod = |name: &str, created, restarts| {
            Some(CountedPod {
                name: name.to_owned(),
                restarts,
                created,
            })
        };
        let mut seen = (None, None);
        for (pod, total) in [
            (None, None),
            (pod("a", 1, 0), Some(0)),
            (pod("a", 1, 0), Some(0)),
            (pod("a", 1, 2), Some(2)),
            (None, Some(2)),
            (pod("a", 1, 2), Some(2)),
            (pod("b", 2, 0), Some(3)),
            (pod("b", 2, 1), Some(4)),
            // The kubelet lost its count.
            (pod("b", 2, 0), Some(4)),
            (pod("b", 2, 1), Some(5)),
            // The first one lingers, evicted, and is the only one until the next is made.
            (pod("a", 1, 2), Some(5)),
            (pod("c", 3, 0), Some(6)),
        ] {
            let said = format!("{pod:?}");
            seen = count(seen.0, seen.1, pod);
            assert_eq!(seen.0, total, "{said}");
        }
        let status = container(json!({"running": {}}), json!({}), 2);
        assert_eq!(container_restarts(&status), 2);
        assert_eq!(container_restarts(&json!({})), 0);
    }
}
