//! #1742 (T008, US1.1): the deployed ops port serves `/metrics`. It lives in the `link` suite, not
//! `ops`: the held daemon registers, and the registry is on the volume, so in `ops` (which runs
//! before `restart`) it left `ops-metrics` behind and `restart`'s "a fresh volume lists nothing"
//! failed (#2539).

use micold_e2e::fleet::cluster::{http_get, OPS_PORT, OPS_SERVICE};
use micold_e2e::platform::env::cluster_or_skip;

/// The deployed ops port serves `/metrics`, counting a held daemon's link.
#[test]
fn metrics_counts_a_held_link_on_the_ops_port() {
    let Some(cluster) = cluster_or_skip("link::metrics") else {
        return;
    };
    let _held = cluster.hold("link-metrics").expect("hold");
    cluster
        .wait_for_daemon("link-metrics", "online", std::time::Duration::from_secs(60))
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
