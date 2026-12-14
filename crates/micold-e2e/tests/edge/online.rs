//! An enrolled edge is Online in under 60 s, exposes no Service or Ingress, and an edge without a
//! valid certificate is refused (stays Offline).

use std::time::{Duration, Instant};

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;

use crate::ONLINE_WITHIN;

/// The edge cluster and the Edge name the edge release enrolled as, from the harness; `None` (after
/// the skip message) when the edge release is not installed.
pub(crate) fn edge_target(test: &str) -> Option<(Cluster, String)> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (Some(name), Some(context), Some(namespace)) = (
        var("MICOLD_E2E_EDGE_NAME"),
        var("MICOLD_E2E_EDGE_CONTEXT"),
        var("MICOLD_E2E_EDGE_NAMESPACE"),
    ) else {
        eprintln!("skipped {test}: MICOLD_E2E_EDGE_NAME, _CONTEXT and _NAMESPACE are not set");
        return None;
    };
    Some((Cluster { namespace, context }, name))
}

/// `status.<field>` of the Edge `name` on the control site; empty while unset.
pub(crate) fn edge_status(cluster: &Cluster, name: &str, field: &str) -> String {
    let path = format!("jsonpath={{.status.{field}}}");
    cluster
        .kubectl(["get", "edge", name, "-o", path.as_str()])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub(crate) fn wait_for_phase(cluster: &Cluster, name: &str, phase: &str, within: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < within {
        if edge_status(cluster, name, "phase") == phase {
            return true;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    false
}

#[test]
fn an_enrolled_edge_is_online_and_exposes_nothing() {
    let Some(control) = cluster_or_skip("edge::online") else {
        return;
    };
    let Some((edge, name)) = edge_target("edge::online") else {
        return;
    };
    assert!(
        wait_for_phase(&control, &name, "Online", ONLINE_WITHIN),
        "Edge {name} not Online within {ONLINE_WITHIN:?} (phase {:?}, reason {:?})",
        edge_status(&control, &name, "phase"),
        edge_status(&control, &name, "reason"),
    );
    // FR-001: nothing inbound on the customer's cluster.
    let out = edge
        .kubectl(["get", "svc,ingress", "-o", "name"])
        .output()
        .expect("kubectl on the edge cluster");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(listed.trim().is_empty(), "edge cluster exposes: {listed}");
}

#[test]
fn an_edge_without_a_valid_certificate_stays_offline() {
    let Some(control) = cluster_or_skip("edge::refused") else {
        return;
    };
    // An Edge CR no pod ever enrolled for: no certificate was issued for it.
    let name = "e2e-never-enrolled";
    let manifest = format!(
        "apiVersion: micold.dev/v1\nkind: Edge\nmetadata:\n  name: {name}\nspec:\n  customer: Never Enrolled\n"
    );
    let apply = control
        .kubectl(["apply", "-f", "-"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .take()
                .expect("stdin")
                .write_all(manifest.as_bytes())?;
            child.wait_with_output()
        })
        .expect("kubectl apply");
    assert!(
        apply.status.success(),
        "{}",
        String::from_utf8_lossy(&apply.stderr)
    );
    assert!(
        wait_for_phase(&control, name, "Offline", Duration::from_secs(30)),
        "Edge {name} never reported Offline"
    );
    // It must stay refused, never flip to Online.
    std::thread::sleep(Duration::from_secs(15));
    assert_eq!(edge_status(&control, name, "phase"), "Offline");
    let _ = control
        .kubectl(["delete", "edge", name, "--wait=false"])
        .output();
}
