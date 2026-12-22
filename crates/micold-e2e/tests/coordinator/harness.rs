//! What the queue cases need beyond the shared stack (#2778 M5, T057): the daemons' start gate
//! lowered to one worker each for one test, and the orchestrator container restarted.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

use micold_e2e::cluster::Cluster;

use crate::support::{container_of, restart_daemon, Api, DAEMONS};

/// A `per_unit_mib` above any host's memory: the daemon's worker cap is then its floor of one.
const HUGE_PER_UNIT_MIB: &str = "per_unit_mib = 100000000";

/// The daemon container's own config file, from the `--config` argument of its main process.
const CONFIG_PATH: &str =
    "f=$(tr '\\0' '\\n' </proc/1/cmdline | grep -x -A1 -e '--config' | tail -n1); test -f \"$f\"";

/// Runs the shell line `change` with `$f` naming `daemon`'s config file.
pub(crate) fn edit_config(api: &Api, daemon: &str, change: &str) {
    let pod = api
        .cluster
        .orchestrator_pod()
        .expect("the orchestrator pod");
    let script = format!("{CONFIG_PATH} && {change}");
    let out = api
        .cluster
        .exec(&pod, &container_of(daemon), &["sh", "-c", &script])
        .expect("kubectl exec into the daemon");
    assert!(
        out.status.success(),
        "editing {daemon}'s config: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Both daemons run with a gate of one worker while this is alive (the placement room refuses a
/// second worker on a daemon with `no_capacity`, whatever the gate mode). Setting it restarts the
/// daemons, which forget their projects (stateless daemon): clone them again afterwards. Dropping
/// it puts the config back and restarts them again, also when the test failed.
pub(crate) struct GateOfOne<'a> {
    api: &'a Api,
}

impl<'a> GateOfOne<'a> {
    pub(crate) fn set(api: &'a Api) -> Self {
        let gate = Self { api };
        for daemon in DAEMONS {
            edit_config(
                api,
                daemon,
                &format!(
                    "grep -q '^{HUGE_PER_UNIT_MIB}$' \"$f\" || {{ \
                     sed 's/^\\[session.start_gate\\]$/&\\n{HUGE_PER_UNIT_MIB}/' \"$f\" >\"$f.new\" \
                     && cat \"$f.new\" >\"$f\"; }} && grep -q '^{HUGE_PER_UNIT_MIB}$' \"$f\""
                ),
            );
            restart_daemon(api, daemon);
        }
        gate
    }

    fn restore(&self) {
        for daemon in DAEMONS {
            edit_config(
                self.api,
                daemon,
                &format!(
                    "grep -v '^{HUGE_PER_UNIT_MIB}$' \"$f\" >\"$f.new\"; cat \"$f.new\" >\"$f\""
                ),
            );
            restart_daemon(self.api, daemon);
        }
    }
}

impl Drop for GateOfOne<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = catch_unwind(AssertUnwindSafe(|| self.restore()));
        } else {
            self.restore();
        }
    }
}

const RESTARTS: &str = r#"{.status.containerStatuses[?(@.name=="orchestrator")].restartCount}"#;

fn restarts(cluster: &Cluster) -> u32 {
    cluster
        .pod_value(RESTARTS)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

/// Stops the orchestrator container (SIGTERM from the kind node) and waits until kubelet has
/// restarted it and the pod is Ready again.
pub(crate) fn restart_orchestrator(api: &Api) {
    let before = restarts(&api.cluster);
    api.cluster
        .signal_orchestrator("TERM")
        .unwrap_or_else(|e| panic!("the orchestrator was not signalled: {e}"));
    api.until(
        "the orchestrator container to restart",
        Duration::from_secs(330),
        || (restarts(&api.cluster) > before).then_some(()),
    );
    api.cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready again");
}
