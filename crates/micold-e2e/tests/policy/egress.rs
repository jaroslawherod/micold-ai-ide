//! US4-1: the orchestrator reaches the database, DNS and port 443 outside the cluster, and nothing else.

use micold_e2e::env::cluster_or_skip;

use crate::probe::{pod_ip, Probe};

/// The labels the chart's orchestrator NetworkPolicy selects (release `micold`).
const ORCHESTRATOR: [(&str, &str); 3] = [
    ("app.kubernetes.io/name", "micold"),
    ("app.kubernetes.io/instance", "micold"),
    ("app.kubernetes.io/component", "orchestrator"),
];

#[test]
fn the_orchestrator_reaches_the_database_dns_and_an_external_443_and_nothing_else() {
    let Some(cluster) = cluster_or_skip("policy::egress") else {
        return;
    };
    let ns = cluster.namespace.clone();
    // The stand-in for a server outside the cluster: on the node's address, which is in neither the
    // pod nor the service range, listening on 443 (allowed) and 8443 (not).
    let outside = Probe::start(
        &cluster,
        &ns,
        &[],
        true,
        "httpd -p 443 -h /tmp && exec httpd -f -p 8443 -h /tmp",
    );
    let node = outside.ip(true);
    // A server inside the cluster on 443: the policy excepts the cluster's own ranges.
    let decoy = Probe::start(&cluster, &ns, &[], false, "exec httpd -f -p 443 -h /tmp");
    let decoy_ip = decoy.ip(false);
    let database = pod_ip(&cluster, &ns, "app.kubernetes.io/component=postgres");
    let dns = pod_ip(&cluster, "kube-system", "k8s-app=kube-dns");

    let probe = Probe::idle(&cluster, &ns, &ORCHESTRATOR);
    assert!(
        probe.reaches_within(&database, 5432, std::time::Duration::from_secs(60)),
        "the database is reachable"
    );
    assert!(probe.reaches(&dns, 53), "DNS over TCP is reachable");
    assert!(
        probe.reaches(&node, 443),
        "an address outside the cluster on 443 is reachable"
    );
    assert!(
        !probe.reaches(&node, 8443),
        "an address outside the cluster on another port is refused"
    );
    assert!(
        !probe.reaches(&decoy_ip, 443),
        "a pod of the cluster on 443 is refused"
    );
    assert!(
        !probe.reaches(&database, 80),
        "the database pod on another port is refused"
    );
    // Control: the same pod without the orchestrator's labels is not selected by the policy.
    let free = Probe::idle(&cluster, &ns, &[]);
    assert!(
        free.reaches(&decoy_ip, 443),
        "a pod the policy does not select reaches the decoy"
    );
}
