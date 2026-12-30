//! #1742 M4 (T041, US3, FR-007, FR-008, SC-003, SC-004): the deployed orchestrator told to stop by
//! SIGTERM fails `/readyz` at once, tells a connected client to reconnect (`going_away`, then close
//! 1012), and exits well inside the 30 s grace period (its own deadline is 25 s), exit code 0,
//! with a second SIGTERM during the drain changing nothing. The daemons and a new client are back
//! on the replacement. Runs on the tokens release (real provisioned daemons, the client API, the
//! ops listener): skips elsewhere. The in-process drain, the stuck write and the 1012 on the
//! links are covered by `crates/micold-orchestrator/tests/orchestrator/shutdown.rs`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_e2e::fleet::cluster::{http_get, Cluster, OPS_PORT, OPS_SERVICE};
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::ws::Ws;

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
        eprintln!("{name}: skipped, it needs the release with real daemons (deploy/environments/e2e/tokens.yaml)");
        return None;
    }
    ready(&cluster);
    let api = Api::open(&cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(180));
    Some((cluster, api))
}

/// A SIGTERM into the container and at once a second one to the same process: `/readyz` is 503 within a few
/// seconds when the poll catches it, the client is told and closed 1012, the container exits 0 inside the deadline, and a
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
    // The drained container's log is followed live from before the signal: the kubelet does not
    // reliably keep it for `logs --previous` once the container has restarted.
    let followed = cluster
        .follow_logs("orchestrator")
        .expect("follow the orchestrator's log");

    // With nothing in flight the drain takes milliseconds and the process (and with it the ops
    // listener and the forward) is gone before a poll started after the signal can look: CI
    // showed `lost connection to pod` 0.3 s after the signal and no 503 ever seen. So `/readyz`
    // is polled from before the signal on a thread, and the drain's start is read from the log.
    let stop = Arc::new(AtomicBool::new(false));
    let poller = {
        let (stop, addr) = (Arc::clone(&stop), ops.addr);
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                if let Some(status) = readyz(addr) {
                    seen.push(status);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            seen
        })
    };
    let signalled = Instant::now();
    // The image is distroless, so the signal goes in from the kind node (Cluster::signal_orchestrator).
    // The second signal follows at once, while it drains, and goes to the same process (it may
    // already be gone): never to the replacement, which it would stop (#3209).
    cluster
        .signal_orchestrator_twice("TERM")
        .unwrap_or_else(|e| panic!("SIGTERM was not sent: {e}"));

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

    stop.store(true, Ordering::Relaxed);
    let seen = poller.join().expect("the /readyz poller");
    // `/readyz` goes 503 with the drain's first step and never back (FR-007); whether the poll
    // caught that window is up to the drain's speed, so it is not required to. That the drain
    // began from the signal is read from the orchestrator's own log, and that the 503 is wired to
    // the drain is `tests/orchestrator/shutdown.rs`.
    let flipped = seen.iter().position(|s| *s != 200);
    if let Some(at) = flipped {
        assert!(
            seen[at..].iter().all(|s| *s == 503),
            "/readyz went not-ready and then answered otherwise: {seen:?}"
        );
    }
    let log = followed.finish();
    assert!(
        log.contains("shutting down") && log.contains("drained"),
        "the followed log does not show the drain (SIGTERM, then \"drained\"):\n{log}"
    );

    ready(&cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(120));
    assert_eq!(
        restarts(&cluster),
        before + 1,
        "one drain, one restart: the second SIGTERM changed nothing and missed the replacement"
    );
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
