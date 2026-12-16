//! #1742 M4 (T041, US3, FR-007, FR-008, SC-003, SC-004): the deployed orchestrator told to stop by
//! SIGTERM fails `/readyz` at once, tells a connected client to reconnect (`going_away`, then close
//! 1012), and exits well inside the 30 s grace period (its own deadline is 25 s), exit code 0,
//! with a second SIGTERM during the drain changing nothing. The daemons and a new client are back
//! on the replacement. Runs on the tokens release (real sidecar daemons, the client API, the
//! ops listener): skips elsewhere. The in-process drain, the stuck write and the 1012 on the
//! links are covered by `crates/micold-daemon/tests/orchestrator/shutdown.rs`.

use std::time::{Duration, Instant};

use micold_e2e::cluster::{http_get, Cluster, OPS_PORT, OPS_SERVICE};
use micold_e2e::env::cluster_or_skip;
use micold_e2e::ws::Ws;

use crate::support::{ready, Api, DAEMONS};

/// The orchestrator's own deadline from the first signal (FR-008); the grace period is 30 s.
const DEADLINE: Duration = Duration::from_secs(25);
/// What an observer polling once a second adds to a measured exit.
const OBSERVER_LAG: Duration = Duration::from_secs(3);

const RESTARTS: &str = r#"{.status.containerStatuses[?(@.name=="orchestrator")].restartCount}"#;
const EXIT_CODE: &str =
    r#"{.status.containerStatuses[?(@.name=="orchestrator")].lastState.terminated.exitCode}"#;

fn restarts(cluster: &Cluster) -> u32 {
    cluster
        .pod_value(RESTARTS)
        .expect("the restart count")
        .trim()
        .parse()
        .unwrap_or(0)
}

/// Reads `ws` until it closes: whether `going_away` came first, and the close, as the harness
/// words it (`code Some(1012)`).
fn until_closed(ws: &mut Ws) -> (bool, String) {
    let mut noticed = false;
    loop {
        match ws.read_text() {
            Ok(text) if text.contains("\"going_away\"") => noticed = true,
            Ok(_) => {}
            Err(e) => return (noticed, e.to_string()),
        }
    }
}

/// `/readyz` through the ops forward: its status, `None` when the forward is gone.
fn readyz(addr: std::net::SocketAddr) -> Option<u16> {
    http_get(addr, "/readyz").ok().map(|(status, _)| status)
}

fn prepared(name: &str) -> Option<(Cluster, Api)> {
    let cluster = cluster_or_skip(name)?;
    if std::env::var("MICOLD_E2E_DAEMONS").as_deref() != Ok("1") {
        eprintln!("{name}: skipped, it needs the release with real daemons (ci/tokens.yaml)");
        return None;
    }
    ready(&cluster);
    let api = Api::open(&cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(180));
    Some((cluster, api))
}

/// A SIGTERM into the container, then a second one a second later: `/readyz` is 503 within a few
/// seconds, the client is told and closed 1012, the container exits 0 inside the deadline, and a
/// second signal does not hold it up.
#[test]
fn a_sigterm_drains_the_orchestrator_and_a_second_one_changes_nothing() {
    let Some((cluster, api)) = prepared("restart::shutdown") else {
        return;
    };
    let ops = cluster
        .port_forward(OPS_SERVICE, OPS_PORT)
        .expect("kubectl port-forward to the ops listener");
    assert_eq!(readyz(ops.addr), Some(200), "ready before the signal");
    let mut ws = api.connect();
    let before = restarts(&cluster);
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");

    let signalled = Instant::now();
    let term = |cluster: &Cluster| {
        cluster
            .exec(&pod, "orchestrator", &["sh", "-c", "kill -TERM 1"])
            .expect("kubectl exec")
    };
    assert!(
        term(&cluster).status.success(),
        "the first SIGTERM was sent"
    );
    let mut not_ready = None;
    while signalled.elapsed() < Duration::from_secs(10) {
        if readyz(ops.addr) == Some(503) {
            not_ready = Some(signalled.elapsed());
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        not_ready.is_some(),
        "/readyz never answered 503 after SIGTERM"
    );

    // A second signal while it drains (it may already be gone: the exec then fails, harmlessly).
    std::thread::sleep(Duration::from_secs(1));
    let _ = term(&cluster);

    let (noticed, closed) = until_closed(&mut ws);
    assert!(noticed, "the client was not sent going_away ({closed})");
    assert!(closed.contains("Some(1012)"), "closed with: {closed}");

    while restarts(&cluster) == before {
        assert!(
            signalled.elapsed() < DEADLINE + OBSERVER_LAG,
            "the container was still running {:?} after SIGTERM",
            signalled.elapsed()
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    let exited_by = signalled.elapsed();
    assert!(
        exited_by < DEADLINE + OBSERVER_LAG,
        "exit took {exited_by:?}"
    );
    let code = cluster.pod_value(EXIT_CODE).expect("the last exit code");
    assert_eq!(
        code.trim(),
        "0",
        "a drained orchestrator exits 0: not 137 (killed), not 3 (the watchdog forced it)"
    );

    ready(&cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(120));
}

/// What a rollout does: the pod is deleted, the orchestrator gets the kubelet's SIGTERM, tells the
/// client to reconnect and exits before the 30 s grace period ends; its replacement is Ready, the
/// daemon links again and a new client signs in.
#[test]
fn a_deleted_pod_tells_the_client_and_leaves_inside_the_grace_period() {
    let Some((cluster, api)) = prepared("restart::shutdown") else {
        return;
    };
    let mut ws = api.connect();
    let started = Instant::now();
    cluster
        .delete_orchestrator_pod()
        .expect("delete the orchestrator pod");
    let gone_after = started.elapsed();
    assert!(
        gone_after < Duration::from_secs(30),
        "the pod took {gone_after:?} to go: the grace period ran out (SIGKILL)"
    );

    let (noticed, closed) = until_closed(&mut ws);
    assert!(noticed, "the client was not sent going_away ({closed})");
    assert!(closed.contains("Some(1012)"), "closed with: {closed}");

    ready(&cluster);
    drop(api);
    let api = Api::open(&cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(120));
    let mut again = api.connect();
    let reply = again
        .ask(serde_json::json!({"type": "list_daemons"}))
        .expect("the replacement answers");
    assert!(reply["rows"].is_array(), "{reply}");
}
