//! Why an instance's pod is not on a node (#2915, research R4): the exact reasons the listener
//! writes, read from the pod's and the Deployment's `status`. Pure.

use serde_json::Value;

use super::spec::Reason;

/// Why a pod of `status` has no node, with the scheduler's own words: no node can take it
/// ([`Reason::Unschedulable`], a wait), or its claim cannot be bound ([`Reason::StorageFailed`], a
/// failure). `None` while the scheduler has not looked at it, also at a
/// scheduling gate (#2996), and once it is placed.
pub fn unscheduled(status: &Value) -> Option<(Reason, String)> {
    let conditions = status["conditions"].as_array()?;
    let refused = conditions
        .iter()
        .find(|c| c["type"] == "PodScheduled" && c["status"] == "False")
        .filter(|c| c["reason"] != "SchedulingGated")?;
    let message = refused["message"].as_str().unwrap_or_default();
    let lower = message.to_ascii_lowercase();
    let storage = [
        "persistentvolumeclaim",
        "persistent volumes to bind",
        "binding volumes",
        "storageclass",
    ]
    .iter()
    .any(|said| lower.contains(said));
    // A node without room is a wait, also when another node lacks the volume.
    let reason = if storage && !lower.contains("insufficient") {
        Reason::StorageFailed
    } else {
        Reason::Unschedulable
    };
    Some((reason, message.to_owned()))
}

/// A resource that the scheduler says a node has too little of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lacked {
    /// Memory.
    Memory,
    /// Processor.
    Cpu,
}

/// The resources that every node lacks which is not closed to the pod, by the scheduler's words
/// (#3079, research R5). Nothing when a node is refused for words that are not understood here.
pub fn lacked_everywhere(message: &str) -> Vec<Lacked> {
    // What preemption says is about pods that could be removed, not about what is free.
    let said = message.split("preemption:").next().unwrap_or_default();
    let Some((head, clauses)) = said.split_once(" nodes are available: ") else {
        return Vec::new();
    };
    let Some(nodes) = head.rsplit('/').next().and_then(|n| n.parse::<u64>().ok()) else {
        return Vec::new();
    };
    let (mut closed, mut memory, mut cpu) = (0, 0, 0);
    for clause in clauses.split(", ").flat_map(|part| part.split(". ")) {
        let Some((count, words)) = clause.trim().split_once(' ') else {
            continue;
        };
        let Ok(count) = count.parse::<u64>() else {
            continue;
        };
        match words.trim_end_matches(['.', ',']) {
            "Insufficient memory" => memory += count,
            "Insufficient cpu" => cpu += count,
            words if closes_a_node(words) => closed += count,
            _ => {}
        }
    }
    [(Lacked::Memory, memory), (Lacked::Cpu, cpu)]
        .into_iter()
        .filter(|&(_, lacking)| lacking > 0 && lacking + closed == nodes)
        .map(|(resource, _)| resource)
        .collect()
}

/// Whether these words refuse a node to the pod whatever is free on it.
fn closes_a_node(words: &str) -> bool {
    words.starts_with("node(s) had untolerated taint")
        || words.starts_with("node(s) were unschedulable")
}

/// What the quota said when the ReplicaSet of a Deployment of `status` could not make its pod.
pub fn quota_refusal(status: &Value) -> Option<String> {
    status["conditions"]
        .as_array()?
        .iter()
        .filter(|c| c["type"] == "ReplicaFailure" && c["status"] == "True")
        .filter_map(|c| c["message"].as_str())
        .find(|message| message.contains("exceeded quota"))
        .map(str::to_owned)
}

/// Whether the quota that refused a pod with this `message` counts limits of `resource` (`memory`
/// or `cpu`), so that the pod needs a smaller limit, not only a smaller request (#3110, #3143).
pub fn quota_counts_limit(message: &str, resource: &str) -> bool {
    let limit = format!("limits.{resource}");
    let Some((_, refusal)) = message.split_once("exceeded quota: ") else {
        return false;
    };
    let requested = refusal.split_once("requested: ").map(|(_, rest)| rest);
    let requested = requested.and_then(|rest| rest.split_once(", used: "));
    requested.is_some_and(|(requested, _)| {
        let mut names = requested.split(',').filter_map(|one| one.split_once('='));
        names.any(|(name, _)| name.trim() == limit)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The status of a pending pod as Kubernetes 1.37 (the kind stack's) writes it.
    fn pending(message: &str) -> Value {
        json!({"phase": "Pending", "qosClass": "Burstable", "conditions": [{
            "lastProbeTime": null, "lastTransitionTime": "2026-12-23T10:00:00Z",
            "observedGeneration": 1, "message": message, "reason": "Unschedulable",
            "status": "False", "type": "PodScheduled"}]})
    }

    #[test]
    fn a_pod_no_node_takes_waits_with_the_schedulers_words() {
        for message in [
            "0/1 nodes are available: 1 Insufficient memory. no new claims to deallocate, \
             preemption: 0/1 nodes are available: 1 No preemption victims found for incoming pod.",
            "0/3 nodes are available: 3 node(s) had untolerated taint(s).",
            "0/2 nodes are available: 1 Insufficient memory, 1 node(s) didn't find available \
             persistent volumes to bind.",
        ] {
            let want = (Reason::Unschedulable, message.to_owned());
            assert_eq!(unscheduled(&pending(message)), Some(want));
        }
    }

    #[test]
    fn a_pod_whose_claim_is_not_bound_is_a_storage_failure() {
        for message in [
            "0/1 nodes are available: pod has unbound immediate PersistentVolumeClaims. \
             preemption: 0/1 nodes are available: 1 Preemption is not helpful for scheduling.",
            "0/1 nodes are available: persistentvolumeclaim \"micold-d1-data\" not found.",
            "0/1 nodes are available: 1 node(s) didn't find available persistent volumes to bind.",
            "running PreBind plugin \"VolumeBinding\": binding volumes: context deadline exceeded",
        ] {
            let (reason, _) = unscheduled(&pending(message)).unwrap();
            assert_eq!(reason, Reason::StorageFailed, "{message}");
        }
    }

    #[test]
    fn a_new_and_a_placed_pod_have_no_reason() {
        assert_eq!(unscheduled(&json!({"phase": "Pending"})), None);
        let placed = json!({"phase": "Pending", "conditions": [
            {"type": "Ready", "status": "False", "reason": "ContainersNotReady"},
            {"type": "PodScheduled", "status": "True"}]});
        assert_eq!(unscheduled(&placed), None);
    }

    #[test]
    fn only_a_quota_that_is_used_up_is_a_quota_refusal() {
        let failure = |message: &str| {
            json!({"observedGeneration": 1, "unavailableReplicas": 1, "conditions": [
                {"type": "Available", "status": "False", "reason": "MinimumReplicasUnavailable",
                 "message": "Deployment does not have minimum availability."},
                {"type": "ReplicaFailure", "status": "True", "reason": "FailedCreate",
                 "message": message}]})
        };
        let used_up =
            "pods \"micold-d1-6d4cf56db6-abcde\" is forbidden: exceeded quota: sessions, \
                       requested: requests.memory=6Gi, used: requests.memory=12Gi, limited: \
                       requests.memory=16Gi";
        assert_eq!(quota_refusal(&failure(used_up)).as_deref(), Some(used_up));
        for other in [
            "pods \"micold-d1-6d4cf56db6-abcde\" is forbidden: failed quota: sessions: must \
             specify limits.memory for: daemon",
            "admission webhook \"policy\" denied the request",
        ] {
            assert_eq!(quota_refusal(&failure(other)), None, "{other}");
        }
        assert_eq!(quota_refusal(&json!({"observedGeneration": 1})), None);
    }

    /// #3110 FR-009, research R6: the quota names what it lacks between `requested:` and `used:`.
    #[test]
    fn only_a_quota_that_lacks_room_for_the_limit_counts_it() {
        let refused = |requested: &str| {
            format!(
                "pods \"micold-d1-6d4cf56db6-abcde\" is forbidden: exceeded quota: sessions, \
                 requested: {requested}, used: limits.memory=12Gi,requests.memory=12Gi, limited: \
                 limits.memory=16Gi,requests.memory=16Gi"
            )
        };
        for counts in [
            "limits.memory=8Gi",
            "limits.memory=8Gi,requests.memory=6Gi",
            "limits.cpu=4,limits.memory=8Gi",
        ] {
            assert!(quota_counts_limit(&refused(counts), "memory"), "{counts}");
        }
        for other in [
            "requests.memory=6Gi",
            "memory=6Gi",
            "limits.cpu=4",
            "pods=1",
        ] {
            assert!(!quota_counts_limit(&refused(other), "memory"), "{other}");
        }
        // #3143: each resource answers for itself.
        for (requested, cpu) in [
            ("limits.cpu=4", true),
            ("limits.cpu=4,limits.memory=8Gi", true),
            ("limits.memory=8Gi", false),
            ("requests.cpu=4", false),
        ] {
            let counted = quota_counts_limit(&refused(requested), "cpu");
            assert_eq!(counted, cpu, "{requested}");
        }
        for none in [
            "exceeded quota: limits.memory=8Gi",
            "0/1 nodes are available: 1 Insufficient memory.",
            "",
        ] {
            assert!(!quota_counts_limit(none, "memory"), "{none}");
        }
    }

    /// #3079, research R5: the scheduler names one reason that closes a node, or all resources
    /// that an open node lacks.
    #[test]
    fn a_resource_is_lacked_everywhere_when_each_open_node_lacks_it() {
        use Lacked::{Cpu, Memory};
        for (message, lacked) in [
            (
                "0/1 nodes are available: 1 Insufficient memory.",
                &[Memory][..],
            ),
            (
                "0/1 nodes are available: 1 Insufficient memory. no new claims to deallocate, \
                 preemption: 0/1 nodes are available: 1 No preemption victims found.",
                &[Memory],
            ),
            (
                "0/3 nodes are available: 1 node(s) had untolerated taint \
                 {node-role.kubernetes.io/control-plane: }, 2 Insufficient memory. preemption: \
                 0/3 nodes are available: 3 Preemption is not helpful for scheduling.",
                &[Memory],
            ),
            (
                "0/3 nodes are available: 1 node(s) were unschedulable, 2 Insufficient cpu.",
                &[Cpu],
            ),
            (
                "0/2 nodes are available: 2 Insufficient cpu, 2 Insufficient memory.",
                &[Memory, Cpu],
            ),
            // One open node lacks only the processor, another only memory.
            (
                "0/2 nodes are available: 1 Insufficient cpu, 1 Insufficient memory.",
                &[],
            ),
            (
                "0/3 nodes are available: 2 Insufficient memory, 1 node(s) didn't match Pod's \
                 node affinity/selector.",
                &[],
            ),
            (
                "0/3 nodes are available: 3 node(s) had untolerated taint(s).",
                &[],
            ),
            // What preemption says does not count.
            (
                "0/1 nodes are available: 1 Too many pods. preemption: 0/1 nodes are available: \
                 1 Insufficient memory.",
                &[],
            ),
            (
                "running PreBind plugin \"VolumeBinding\": context deadline exceeded",
                &[],
            ),
            ("", &[]),
        ] {
            assert_eq!(lacked_everywhere(message), lacked, "{message}");
        }
    }

    /// #2996: a pod at its scheduling gate has not been looked at; it does not lack room.
    #[test]
    fn a_pod_at_its_gate_is_not_without_a_node() {
        let mut gated = pending("Scheduling is blocked due to non-empty scheduling gates");
        gated["conditions"][0]["reason"] = json!("SchedulingGated");
        assert_eq!(unscheduled(&gated), None);
    }
}
