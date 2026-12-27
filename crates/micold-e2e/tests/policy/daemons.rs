//! #3015: the policy of the daemon pods, enforced by Calico, on pods with the daemon label in a sessions namespace of their own. The
//! same from real workers' pods, with every blocked range, is the `workers` suite's `reach`.

use std::time::Duration;

use micold_e2e::fleet::daemons::sessions;
use micold_e2e::fleet::network_policy::{check, Deleted};
use micold_e2e::fleet::outside::{self, clone_and_push};
use micold_e2e::fleet::probe::{pod_ip, Probe};
use micold_e2e::platform::env::cluster_or_skip;

/// What the policy selects a daemon pod by.
const DAEMON: [(&str, &str); 1] = [("micold.dev/daemon", "e2e-policy")];
/// The daemon image of this run: it has git.
const DAEMON_IMAGE: &str = "micold-daemon:e2e";
const KUBELET_PORT: u16 = 10250;
const WAIT: Duration = Duration::from_secs(60);

#[test]
fn d1_a_daemon_pod_opens_only_443_of_a_public_address_and_nobody_opens_it() {
    let Some(cluster) = cluster_or_skip("policy::daemons::d1") else {
        return;
    };
    let pods = sessions(&cluster);
    let ns = &pods.namespace;
    let listen = "exec httpd -f -p 443 -h /tmp";
    let neighbour = Probe::start(&cluster, ns, &[], false, listen);
    let listening_daemon = Probe::start(&cluster, ns, &DAEMON, false, listen);
    let ordinary = Probe::idle(&cluster, ns, &[]);
    let daemon = Probe::idle(&cluster, ns, &DAEMON);
    let node = Probe::start(&cluster, ns, &[], true, "sleep 3600");
    let node_ip = node.ip(true);

    // Each beside an ordinary pod that gets through, so a closed port is the policy and not a dead server.
    for (what, host, port) in [
        (
            "the database",
            pod_ip(
                &cluster,
                &cluster.namespace,
                "app.kubernetes.io/component=postgres",
            ),
            5432,
        ),
        ("another pod on 443", neighbour.ip(false), 443),
        (
            "another port of a public address",
            outside::PUBLIC.to_owned(),
            outside::OTHER_PORT,
        ),
        // What the guide says of the pod's own node: Calico closes it (research R10).
        ("the pod's own node", node_ip, KUBELET_PORT),
    ] {
        assert!(
            ordinary.reaches_within(&host, port, WAIT),
            "an ordinary pod reaches {what} ({host}:{port})"
        );
        assert!(
            daemon.closed_within(&host, port, WAIT),
            "a daemon pod does not reach {what} ({host}:{port})"
        );
    }
    for pod in [&ordinary, &daemon] {
        assert!(
            pod.reaches_within(outside::PUBLIC, outside::TLS_PORT, WAIT),
            "{} reaches a public address on 443",
            pod.name
        );
    }

    let listening = listening_daemon.ip(false);
    assert!(
        listening_daemon.reaches_within("127.0.0.1", 443, WAIT),
        "the daemon pod listens"
    );
    for pod in [&ordinary, &daemon] {
        assert!(
            pod.closed_within(&listening, 443, WAIT),
            "{} opens a port of a daemon pod",
            pod.name
        );
    }
    // And what it says of the way back: a process on the node itself opens a daemon pod's port.
    assert!(
        node.reaches_within(&listening, 443, WAIT),
        "the node opens a port of its own daemon pod"
    );

    let git = Probe::of_image(&cluster, ns, &DAEMON, false, DAEMON_IMAGE, "sleep 3600");
    clone_and_push(&pods, &git.name, "probe", "d1").expect("a clone and a push over TLS on 443");
}

#[test]
fn d2_the_check_passes_and_says_so_once_the_policy_is_gone() {
    let Some(cluster) = cluster_or_skip("policy::daemons::d2") else {
        return;
    };
    let enforced = check(&cluster);
    assert!(
        enforced.success && enforced.output.contains("ok: a daemon pod cannot reach "),
        "the check passes with the policy on: {}",
        enforced.output
    );
    let _back = Deleted::policy(&sessions(&cluster));
    let gone = check(&cluster);
    assert!(
        !gone.success && gone.not_restricted() && !gone.did_not_work(),
        "the check says that a daemon pod is not restricted: {}",
        gone.output
    );
}
