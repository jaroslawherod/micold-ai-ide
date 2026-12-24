//! Where the kind suites' real daemons run, so a test names a daemon by its listing id and nothing
//! else (#2838): commands, logs, restarts, files and relay ports all go through here. Each is a
//! provisioned pod: the Deployment `micold-<id>` in the sessions namespace (`scripts/e2e/e2e-kind-daemons.sh`).

use std::process::Output;
use std::sync::LazyLock;

use crate::fleet::cluster::{Cluster, PortForward};

/// The daemon container's name in its pod.
const CONTAINER: &str = "daemon";

/// The data volume of a provisioned daemon: its data directory, clones and `HOME`.
const VOLUME: &str = "/var/lib/micold-daemon";

/// Every daemon of the release, the older-capability one last: `MICOLD_E2E_DAEMON_IDS`
/// (comma-separated), set by the harness script that added them.
static IDS: LazyLock<[&'static str; 3]> = LazyLock::new(|| {
    let listed = std::env::var("MICOLD_E2E_DAEMON_IDS").expect(
        "MICOLD_E2E_DAEMON_IDS names the release's three daemons (scripts/e2e/e2e-kind.sh)",
    );
    let ids: Vec<&'static str> = listed
        .split(',')
        .map(|id| &*Box::leak(id.trim().to_owned().into_boxed_str()))
        .collect();
    ids.try_into()
        .unwrap_or_else(|_| panic!("MICOLD_E2E_DAEMON_IDS names three daemons: {listed}"))
});

/// The daemons a test places work on, by listing id.
pub static DAEMONS: LazyLock<[&'static str; 2]> = LazyLock::new(|| [IDS[0], IDS[1]]);

/// A daemon that announces only `sessions`, as one of an older release does.
pub static OLDER: LazyLock<&'static str> = LazyLock::new(|| IDS[2]);

/// The daemons `MICOLD_E2E_DAEMON_IDS` names; none on a release whose daemons are made by its tests.
pub fn named() -> Vec<&'static str> {
    match std::env::var_os("MICOLD_E2E_DAEMON_IDS") {
        Some(ids) if !ids.is_empty() => IDS.to_vec(),
        _ => Vec::new(),
    }
}

/// `cluster` in the namespace the daemons run in: `MICOLD_E2E_SESSIONS_NAMESPACE`, else
/// `<release namespace>-sessions`.
pub fn sessions(cluster: &Cluster) -> Cluster {
    Cluster {
        namespace: std::env::var("MICOLD_E2E_SESSIONS_NAMESPACE")
            .unwrap_or_else(|_| format!("{}-sessions", cluster.namespace)),
        context: cluster.context.clone(),
    }
}

/// `daemon`'s Deployment. Where the harness named the daemons, it must be one of them.
fn deployment(daemon: &str) -> String {
    let named = named();
    assert!(
        named.is_empty() || named.contains(&daemon),
        "{daemon} is not one of {named:?}"
    );
    format!("deployment/micold-{daemon}")
}

/// Runs `command` beside the orchestrator's data volume (`/var/lib/micold`), in the harness's
/// `orchestrator-files` pod: the orchestrator's own image has no shell. A command that fails is an
/// error, so a scan that did not run is never an empty one.
pub fn orchestrator_files(cluster: &Cluster, command: &[&str]) -> std::io::Result<Output> {
    let out = cluster.exec("pod/orchestrator-files", "files", command)?;
    if out.status.success() {
        return Ok(out);
    }
    Err(std::io::Error::other(format!(
        "{command:?} beside the orchestrator's data volume: {}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    )))
}

/// Runs `command` where `daemon` runs.
pub fn exec(cluster: &Cluster, daemon: &str, command: &[&str]) -> std::io::Result<Output> {
    sessions(cluster).exec(&deployment(daemon), CONTAINER, command)
}

/// Stops `daemon`'s process. The exec may drop with the process it ran beside, so there is no
/// result.
pub fn terminate(cluster: &Cluster, daemon: &str) {
    let _ = exec(cluster, daemon, &["sh", "-c", "kill -TERM 1"]);
}

/// `daemon`'s log; `previous` reads the one before its last restart.
pub fn logs(cluster: &Cluster, daemon: &str, previous: bool) -> std::io::Result<String> {
    let target = deployment(daemon);
    let mut args = vec!["logs", &target, "-c", CONTAINER];
    if previous {
        args.push("--previous");
    }
    let out = sessions(cluster).kubectl(args).output()?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// A field of `daemon`'s container status, by `kubectl` JSONPath (`restartCount`).
pub fn status(cluster: &Cluster, daemon: &str, field: &str) -> Result<String, String> {
    deployment(daemon); // a daemon of the release
    let selector = format!("micold.dev/daemon={daemon}");
    let jsonpath = format!(
        "jsonpath={{.items[0].status.containerStatuses[?(@.name==\"{CONTAINER}\")].{field}}}"
    );
    let out = sessions(cluster)
        .kubectl(["get", "pods", "-l", &selector, "-o", &jsonpath])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "kubectl get pods -l {selector}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Port `port` of `daemon`'s loopback (its MCP relay listens there), forwarded to this machine.
pub fn port_forward(cluster: &Cluster, daemon: &str, port: u16) -> std::io::Result<PortForward> {
    sessions(cluster).port_forward(&deployment(daemon), port)
}

/// The directory of `daemon`'s volume: its data directory, clones and `HOME`.
pub fn volume_dir(daemon: &str) -> String {
    deployment(daemon); // a daemon of the release
    VOLUME.to_owned()
}

/// `daemon`'s data directory (`data_dir` of its daemon.toml).
pub fn data_dir(daemon: &str) -> String {
    format!("{}/daemon", volume_dir(daemon))
}
