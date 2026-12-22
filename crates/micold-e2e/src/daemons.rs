//! Where the kind suites' real daemons run, so a test names a daemon by its listing id and nothing
//! else (#2838): commands, logs, restarts, files and relay ports all go through here.

use std::process::Output;
use std::sync::LazyLock;

use crate::cluster::{Cluster, PortForward};

/// Every daemon of the release, the older-capability one last: `MICOLD_E2E_DAEMON_IDS`
/// (comma-separated) when the harness script sets it, else the chart's sidecars.
static IDS: LazyLock<[&'static str; 3]> = LazyLock::new(|| {
    let Ok(listed) = std::env::var("MICOLD_E2E_DAEMON_IDS") else {
        return ["local-0", "local-1", "local-2"];
    };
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

fn container(daemon: &str) -> String {
    let index = IDS
        .iter()
        .position(|d| *d == daemon)
        .unwrap_or_else(|| panic!("{daemon} is not one of {:?}", *IDS));
    format!("daemon-{index}")
}

/// Runs `command` where `daemon` runs.
pub fn exec(cluster: &Cluster, daemon: &str, command: &[&str]) -> std::io::Result<Output> {
    cluster.exec(&cluster.orchestrator_pod()?, &container(daemon), command)
}

/// Stops `daemon`'s process. The exec may drop with the process it ran beside, so there is no
/// result.
pub fn terminate(cluster: &Cluster, daemon: &str) {
    let _ = exec(cluster, daemon, &["sh", "-c", "kill -TERM 1"]);
}

/// `daemon`'s log; `previous` reads the one before its last restart.
pub fn logs(cluster: &Cluster, daemon: &str, previous: bool) -> std::io::Result<String> {
    cluster.logs(&container(daemon), previous)
}

/// A field of `daemon`'s container status, by `kubectl` JSONPath (`restartCount`).
pub fn status(cluster: &Cluster, daemon: &str, field: &str) -> Result<String, String> {
    let name = container(daemon);
    cluster
        .pod_value(&format!(
            "{{.status.containerStatuses[?(@.name==\"{name}\")].{field}}}"
        ))
        .map_err(|e| e.to_string())
}

/// Port `port` of `daemon`'s loopback (its MCP relay listens there), forwarded to this machine.
pub fn port_forward(cluster: &Cluster, daemon: &str, port: u16) -> std::io::Result<PortForward> {
    container(daemon); // a name of the release; a sidecar shares the orchestrator pod's loopback
    let pod = cluster.orchestrator_pod()?;
    cluster.port_forward(&format!("pod/{pod}"), port)
}

/// The directory of `daemon`'s volume: its data directory, clones and `HOME`.
pub fn volume_dir(daemon: &str) -> String {
    format!("/var/lib/micold-daemons/{}", container(daemon))
}

/// `daemon`'s data directory (`data_dir` of its daemon.toml).
pub fn data_dir(daemon: &str) -> String {
    format!("{}/daemon", volume_dir(daemon))
}
