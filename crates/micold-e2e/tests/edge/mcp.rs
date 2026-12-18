//! #2051 M2 (US2, FR-003, FR-004, SC-003, SC-005) on kind: the edge's Kubernetes MCP server can
//! read pods but not write, and only in its namespaces; both MCP servers run with their read-only
//! flags; after the control site's orchestrator restarts (the edge's link drops and in-flight calls
//! fail), the edge links again within the reconnect window. The proxied call itself (`tools/list`,
//! `tools/call`, the offline error and its recovery) is covered over a real link by
//! `micold-daemon`'s `edge_mcp_proxy` and `edge_relay` tests.

use std::process::Output;
use std::time::Duration;

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;

use crate::online::{edge_status, edge_target, wait_for_phase};
use crate::ONLINE_WITHIN;

/// The orchestrator pod's restart plus the link's reconnect backoff (#1725).
const RETURN_WITHIN: Duration = Duration::from_secs(180);

fn run(out: std::io::Result<Output>) -> String {
    let out = out.expect("kubectl");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The edge release's Deployment, which is also its ServiceAccount's name.
fn release(edge: &Cluster) -> String {
    run(edge
        .kubectl([
            "get",
            "deploy",
            "-l",
            "app.kubernetes.io/name=micold-edge",
            "-o",
            "jsonpath={.items[0].metadata.name}",
        ])
        .output())
}

/// `kubectl auth can-i <verb> <resource>` as the edge's ServiceAccount in `namespace`.
fn can_i(edge: &Cluster, account: &str, verb: &str, resource: &str, namespace: &str) -> bool {
    let who = format!("system:serviceaccount:{}:{account}", edge.namespace);
    let answer = run(edge
        .kubectl([
            "auth", "can-i", verb, resource, "-n", namespace, "--as", &who,
        ])
        .output());
    answer == "yes"
}

#[test]
fn the_kubernetes_server_reads_pods_but_cannot_write_and_stays_in_its_namespaces() {
    let Some((edge, _)) = edge_target("edge::mcp_rbac") else {
        return;
    };
    let account = release(&edge);
    assert!(!account.is_empty(), "no micold-edge Deployment");
    let ns = edge.namespace.clone();
    assert!(can_i(&edge, &account, "list", "pods", &ns));
    for (verb, resource) in [
        ("create", "pods"),
        ("delete", "pods"),
        ("patch", "deployments"),
        ("update", "configmaps"),
    ] {
        assert!(
            !can_i(&edge, &account, verb, resource, &ns),
            "the edge's ServiceAccount may {verb} {resource} (FR-003)"
        );
    }
    assert!(
        !can_i(&edge, &account, "list", "pods", "kube-system"),
        "the edge reads outside its namespaces"
    );
}

#[test]
fn both_mcp_servers_run_with_their_read_only_flags() {
    let Some((edge, _)) = edge_target("edge::mcp_flags") else {
        return;
    };
    let args = |container: &str| {
        let path =
            format!("jsonpath={{.spec.template.spec.containers[?(@.name==\"{container}\")].args}}");
        run(edge
            .kubectl(["get", "deploy", &release(&edge), "-o", &path])
            .output())
    };
    assert!(args("mcp-grafana").contains("--disable-write"), "FR-004");
    assert!(args("mcp-kubernetes").contains("--read-only"), "FR-004");
}

#[test]
fn the_edge_links_again_after_the_orchestrator_restarts() {
    let Some(control) = cluster_or_skip("edge::mcp_restart") else {
        return;
    };
    let Some((_, name)) = edge_target("edge::mcp_restart") else {
        return;
    };
    assert!(wait_for_phase(&control, &name, "Online", ONLINE_WITHIN));
    let seen = edge_status(&control, &name, "lastSeen");
    control
        .delete_orchestrator_pod()
        .expect("delete the orchestrator pod");
    control
        .wait_ready(Duration::from_secs(120))
        .expect("a new orchestrator pod");
    let started = std::time::Instant::now();
    let back = loop {
        if edge_status(&control, &name, "phase") == "Online"
            && edge_status(&control, &name, "lastSeen") != seen
        {
            break true;
        }
        if started.elapsed() > RETURN_WITHIN {
            break false;
        }
        std::thread::sleep(Duration::from_secs(2));
    };
    assert!(
        back,
        "Edge {name} not linked again within {RETURN_WITHIN:?} (phase {:?}, reason {:?})",
        edge_status(&control, &name, "phase"),
        edge_status(&control, &name, "reason"),
    );
}
