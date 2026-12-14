//! The ops contract (specs/1981-kube-e2e/contracts/ops-http.md) on the deployed listener.

use micold_e2e::cluster::{http_get, OPS_PORT, OPS_SERVICE};
use micold_e2e::env::cluster_or_skip;

#[test]
fn an_unknown_path_answers_404_and_the_probes_still_pass() {
    let Some(cluster) = cluster_or_skip("ops::endpoints") else {
        return;
    };
    let forward = cluster
        .port_forward(OPS_SERVICE, OPS_PORT)
        .expect("kubectl port-forward");
    let (status, body) = http_get(forward.addr, "/nope").expect("GET /nope");
    assert_eq!(status, 404, "GET /nope: {body}");
    let (status, body) = http_get(forward.addr, "/readyz").expect("GET /readyz");
    assert_eq!((status, body.trim()), (200, "ready"));
}

/// #1742 (T008, US1.1): the deployed ops port serves `/metrics`, counting a held daemon's link.
#[test]
fn metrics_counts_a_held_link_on_the_ops_port() {
    let Some(cluster) = cluster_or_skip("ops::endpoints") else {
        return;
    };
    let _held = cluster.hold("ops-metrics").expect("hold");
    cluster
        .wait_for_daemon("ops-metrics", "online", std::time::Duration::from_secs(60))
        .expect("online while held");
    let forward = cluster
        .port_forward(OPS_SERVICE, OPS_PORT)
        .expect("kubectl port-forward");
    let linked = |body: &str| {
        body.lines()
            .find_map(|l| l.strip_prefix("micold_orchestrator_linked_daemons "))
            .map(str::to_owned)
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let (status, body) = http_get(forward.addr, "/metrics").expect("GET /metrics");
        assert_eq!(status, 200, "GET /metrics: {body}");
        if linked(&body).as_deref() == Some("1") {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "linked_daemons never read 1:\n{body}"
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
