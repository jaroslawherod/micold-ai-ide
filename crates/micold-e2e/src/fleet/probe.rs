//! Probe pods and the `nc` they run, for the suites that test the network policies (`policy`, `workers`).

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::fleet::cluster::Cluster;

/// A small image with `nc -z -w` and `httpd`; the cluster pulls it (the job has network).
const IMAGE: &str = "docker.io/library/busybox:1.37.0";
static NEXT: AtomicU32 = AtomicU32::new(0);

/// `kubectl --context <ctx> <args>`, with no namespace: the probes live in several.
pub fn kubectl(cluster: &Cluster, args: &[&str]) -> Command {
    let mut cmd = Command::new("kubectl");
    cmd.arg("--context").arg(&cluster.context).args(args);
    cmd
}

fn run(cmd: &mut Command, what: &str) -> String {
    let out = cmd.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(
        out.status.success(),
        "{what}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A pod removed again when dropped.
pub struct Probe {
    context: String,
    pub namespace: String,
    pub name: String,
}

impl Probe {
    /// Starts a pod running `command` (default: sleep) with `labels` in `namespace`, and waits
    /// until it is Ready. `host_network` puts it on the node's address: the stand-in for a server
    /// outside the cluster's pod and service ranges.
    pub fn start(
        cluster: &Cluster,
        namespace: &str,
        labels: &[(&str, &str)],
        host_network: bool,
        command: &str,
    ) -> Probe {
        Probe::of_image(cluster, namespace, labels, host_network, IMAGE, command)
    }

    /// [`Probe::start`] from another image, which the node has or can pull.
    pub fn of_image(
        cluster: &Cluster,
        namespace: &str,
        labels: &[(&str, &str)],
        host_network: bool,
        image: &str,
        command: &str,
    ) -> Probe {
        let name = format!(
            "probe-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let label_lines: String = labels
            .iter()
            .map(|(k, v)| format!("    {k}: {v}\n"))
            .collect();
        let manifest = format!(
            "apiVersion: v1\nkind: Pod\nmetadata:\n  name: {name}\n  namespace: {namespace}\n  labels:\n    micold-e2e: probe\n{label_lines}spec:\n  hostNetwork: {host_network}\n  terminationGracePeriodSeconds: 0\n  containers:\n    - name: probe\n      image: {image}\n      command: [\"sh\", \"-c\", {command:?}]\n      readinessProbe:\n        exec:\n          command: [\"true\"]\n"
        );
        let mut child = kubectl(cluster, &["apply", "-f", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("kubectl apply");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(manifest.as_bytes())
            .expect("write manifest");
        assert!(
            child.wait().expect("kubectl apply").success(),
            "apply {name}"
        );
        run(
            &mut kubectl(
                cluster,
                &[
                    "-n",
                    namespace,
                    "wait",
                    &format!("pod/{name}"),
                    "--for=condition=Ready",
                    "--timeout=180s",
                ],
            ),
            "wait for the probe",
        );
        Probe {
            context: cluster.context.clone(),
            namespace: namespace.to_owned(),
            name,
        }
    }

    /// A pod that only waits.
    pub fn idle(cluster: &Cluster, namespace: &str, labels: &[(&str, &str)]) -> Probe {
        Probe::start(cluster, namespace, labels, false, "sleep 3600")
    }

    /// The pod's address, or the node's with `host`.
    pub fn ip(&self, host: bool) -> String {
        let field = if host { "hostIP" } else { "podIP" };
        run(
            Command::new("kubectl").args([
                "--context",
                &self.context,
                "-n",
                &self.namespace,
                "get",
                "pod",
                &self.name,
                "-o",
                &format!("jsonpath={{.status.{field}}}"),
            ]),
            "pod address",
        )
    }

    /// Whether a TCP connection to `host:port` opens within 3 s, run from this pod.
    pub fn reaches(&self, host: &str, port: u16) -> bool {
        Command::new("kubectl")
            .args([
                "--context",
                &self.context,
                "-n",
                &self.namespace,
                "exec",
                &self.name,
                "--",
                "nc",
                "-z",
                "-w",
                "3",
                host,
                &port.to_string(),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// Polls `reaches` until it is true or `within` passes: a listener may need a moment.
    pub fn reaches_within(&self, host: &str, port: u16, within: Duration) -> bool {
        let end = std::time::Instant::now() + within;
        loop {
            if self.reaches(host, port) {
                return true;
            }
            if std::time::Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    /// Whether three tries in a row at `host:port` fail before `within` passes: a policy may need a moment to reach a new pod.
    /// Only a pod that opens the same port shows that this is not a dead server.
    pub fn closed_within(&self, host: &str, port: u16, within: Duration) -> bool {
        closed_within(within, || self.reaches(host, port))
    }
}

/// Whether `open` answers false three times in a row before `within` passes.
pub fn closed_within(within: Duration, open: impl Fn() -> bool) -> bool {
    let end = std::time::Instant::now() + within;
    let mut failed = 0;
    loop {
        failed = if open() { 0 } else { failed + 1 };
        if failed == 3 {
            return true;
        }
        if std::time::Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        let _ = Command::new("kubectl")
            .args([
                "--context",
                &self.context,
                "-n",
                &self.namespace,
                "delete",
                "pod",
                &self.name,
                "--wait=false",
                "--ignore-not-found",
            ])
            .stdout(Stdio::null())
            .status();
    }
}

/// The address of the first Ready pod with `selector` in `namespace`.
pub fn pod_ip(cluster: &Cluster, namespace: &str, selector: &str) -> String {
    run(
        &mut kubectl(
            cluster,
            &[
                "-n",
                namespace,
                "get",
                "pods",
                "-l",
                selector,
                "-o",
                "jsonpath={.items[0].status.podIP}",
            ],
        ),
        "pod address by selector",
    )
}

/// Creates `namespace` when missing.
pub fn ensure_namespace(cluster: &Cluster, namespace: &str) {
    let exists = kubectl(cluster, &["get", "namespace", namespace])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !exists {
        run(
            &mut kubectl(cluster, &["create", "namespace", namespace]),
            "create namespace",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_port_is_closed_after_three_failed_tries_in_a_row() {
        let tries = Cell::new(0);
        let answers = [true, false, false, true, false, false, false];
        assert!(closed_within(Duration::from_secs(30), || {
            tries.set(tries.get() + 1);
            answers[tries.get() - 1]
        }));
        assert_eq!(tries.get(), answers.len());
        assert!(!closed_within(Duration::ZERO, || true));
        assert!(!closed_within(Duration::ZERO, || false));
    }
}
