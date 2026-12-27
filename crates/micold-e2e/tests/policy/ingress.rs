//! US4-2: only the gateway namespace reaches the API and web ports; the ops port only the monitoring namespace.

use std::time::Duration;

use micold_e2e::fleet::cluster::OPS_PORT;
use micold_e2e::platform::env::cluster_or_skip;

use micold_e2e::fleet::probe::{ensure_namespace, pod_ip, Probe};

const API_PORT: u16 = 8730;
const WEB_PORT: u16 = 8080;

#[test]
fn only_the_gateway_namespace_reaches_api_and_web_and_only_monitoring_reaches_ops() {
    let Some(cluster) = cluster_or_skip("policy::ingress") else {
        return;
    };
    let ns = cluster.namespace.clone();
    let orchestrator = pod_ip(&cluster, &ns, "app.kubernetes.io/component=orchestrator");
    let web = pod_ip(&cluster, &ns, "app.kubernetes.io/component=web");
    for namespace in ["envoy-gateway-system", "monitoring", "other"] {
        ensure_namespace(&cluster, namespace);
    }
    let gateway = Probe::idle(&cluster, "envoy-gateway-system", &[]);
    let monitoring = Probe::idle(&cluster, "monitoring", &[]);
    let other = Probe::idle(&cluster, "other", &[]);

    let wait = Duration::from_secs(90);
    assert!(
        gateway.reaches_within(&orchestrator, API_PORT, wait),
        "the gateway namespace reaches the API"
    );
    assert!(
        gateway.reaches(&web, WEB_PORT),
        "the gateway namespace reaches the web UI"
    );
    assert!(
        monitoring.reaches_within(&orchestrator, OPS_PORT, wait),
        "the monitoring namespace reaches the ops port"
    );

    assert!(
        !other.reaches(&orchestrator, API_PORT),
        "another namespace does not reach the API"
    );
    assert!(
        !other.reaches(&web, WEB_PORT),
        "another namespace does not reach the web UI"
    );
    assert!(
        !other.reaches(&orchestrator, OPS_PORT),
        "another namespace does not reach the ops port"
    );
    assert!(
        !monitoring.reaches(&orchestrator, API_PORT),
        "the monitoring namespace does not reach the API"
    );
    assert!(
        !gateway.reaches(&orchestrator, OPS_PORT),
        "the gateway namespace does not reach the ops port"
    );
}
