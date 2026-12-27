//! The network policy of the daemon pods (#3015) as an administrator handles it: the check's command as the release's notes print
//! it, and the policy taken away for the moment.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::fleet::cluster::Cluster;

/// The policy's name for the release `micold`.
const POLICY: &str = "networkpolicy/micold-daemons";

/// The start of the one line of the notes that is the check's command.
const COMMAND: &str = "out=$(helm test ";

/// What the check said.
#[derive(Debug)]
pub struct Checked {
    pub success: bool,
    pub output: String,
}

impl Checked {
    /// A pod's line says that a daemon pod got through. The notes, which Helm prints too, hold no such line.
    pub fn not_restricted(&self) -> bool {
        self.output
            .contains("NOT RESTRICTED: a daemon pod reached ")
    }

    /// The command's own verdict on a run without one, or a pod's line that the target was not reached.
    pub fn did_not_work(&self) -> bool {
        self.output.lines().any(|l| {
            let l = l.trim();
            l == "THE TEST DID NOT WORK" || l.contains("THE TEST DID NOT WORK: ")
        })
    }
}

/// The command in `notes`, as an administrator copies it.
fn command_of(notes: &str) -> Option<&str> {
    notes
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(COMMAND))
}

/// Runs the check as the notes of the release `micold` say.
pub fn check(cluster: &Cluster) -> Checked {
    let notes = Command::new("helm")
        .args(["get", "notes", "micold", "-n", &cluster.namespace])
        .args(["--kube-context", &cluster.context])
        .output()
        .expect("helm get notes");
    let notes = String::from_utf8_lossy(&notes.stdout).into_owned();
    let command = command_of(&notes).unwrap_or_else(|| panic!("no command in the notes: {notes}"));
    let out = Command::new("sh")
        .args(["-c", command])
        .env("HELM_KUBECONTEXT", &cluster.context)
        .output()
        .expect("the check's command");
    Checked {
        success: out.status.success(),
        output: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

/// `networkPolicy.daemons` of the release `micold`, as its values have it.
pub fn setting(cluster: &Cluster) -> Value {
    let out = Command::new("helm")
        .args(["get", "values", "micold", "-a", "-o", "json"])
        .args(["-n", &cluster.namespace, "--kube-context", &cluster.context])
        .output()
        .expect("helm get values");
    let values: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    values["networkPolicy"]["daemons"].clone()
}

/// Upgrades the release `micold` with its own values and `networkPolicy.daemons` as `daemons` says, from the chart of
/// `MICOLD_E2E_CHART`. A suite that patched one of its objects does not hold the upgrade up.
pub fn upgrade(cluster: &Cluster, daemons: &Value) {
    let chart = std::env::var("MICOLD_E2E_CHART").expect("MICOLD_E2E_CHART names the chart");
    let out = Command::new("helm")
        .args(["upgrade", "micold", &chart, "--reuse-values"])
        .args(["--set-json", &format!("networkPolicy.daemons={daemons}")])
        .args(["--force-conflicts", "-n", &cluster.namespace])
        .args(["--kube-context", &cluster.context])
        .output()
        .expect("helm upgrade");
    assert!(
        out.status.success(),
        "helm upgrade: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// What a new object may not have: the server fills it in.
fn as_new(mut object: Value) -> Value {
    if let Some(meta) = object["metadata"].as_object_mut() {
        for key in [
            "uid",
            "resourceVersion",
            "generation",
            "creationTimestamp",
            "managedFields",
        ] {
            meta.remove(key);
        }
    }
    object
}

/// The policy deleted from the cluster, and put back when dropped, as Helm's own object: a later upgrade changes it.
pub struct Deleted {
    sessions: Cluster,
    policy: Value,
}

impl Deleted {
    /// Deletes the policy of `sessions`' namespace.
    pub fn policy(sessions: &Cluster) -> Deleted {
        let out = sessions
            .kubectl(["get", POLICY, "-o", "json"])
            .output()
            .expect("kubectl get");
        let policy = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "no {POLICY} in {}: {e}: {}",
                sessions.namespace,
                String::from_utf8_lossy(&out.stderr)
            )
        });
        let status = sessions
            .kubectl(["delete", POLICY])
            .stdout(Stdio::null())
            .status()
            .expect("kubectl delete");
        assert!(status.success(), "delete {POLICY}");
        Deleted {
            sessions: Cluster {
                namespace: sessions.namespace.clone(),
                context: sessions.context.clone(),
            },
            policy: as_new(policy),
        }
    }
}

impl Drop for Deleted {
    fn drop(&mut self) {
        let child = self
            .sessions
            .kubectl(["apply", "--server-side", "--field-manager=helm", "-f", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn();
        let Ok(mut child) = child else {
            eprintln!("{POLICY} is not back");
            return;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(self.policy.to_string().as_bytes());
        }
        if !child.wait().is_ok_and(|s| s.success()) {
            eprintln!("{POLICY} is not back");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_command_is_one_line_of_the_notes() {
        let notes =
            "NOTES:\nCheck it:\n\n  out=$(helm test micold -n x); echo \"THE TEST DID NOT WORK\"\n";
        assert_eq!(
            command_of(notes),
            Some("out=$(helm test micold -n x); echo \"THE TEST DID NOT WORK\"")
        );
        assert_eq!(command_of("NOTES:\nhelm test\n"), None);
    }

    #[test]
    fn a_verdict_is_a_line_and_not_the_command_that_looks_for_it() {
        let said = |output: &str| Checked {
            success: false,
            output: output.to_owned(),
        };
        let notes = "  out=$(helm test m); case $out in *\"NOT RESTRICTED\"\": a daemon pod\"*) ;; *) echo \"THE TEST DID NOT WORK\";; esac";
        assert!(!said(notes).not_restricted() && !said(notes).did_not_work());
        let reached = format!("NOT RESTRICTED: a daemon pod reached 10.0.0.1:8080\n{notes}");
        assert!(said(&reached).not_restricted() && !said(&reached).did_not_work());
        for line in [
            "THE TEST DID NOT WORK",
            "msg=\"THE TEST DID NOT WORK: an ordinary pod cannot reach 10.0.0.1:8080\"",
        ] {
            let text = format!("{notes}\n{line}\n");
            assert!(!said(&text).not_restricted() && said(&text).did_not_work());
        }
    }

    #[test]
    fn a_policy_is_put_back_without_what_the_server_wrote() {
        let object = json!({"kind": "NetworkPolicy", "metadata": {"name": "a", "uid": "1", "resourceVersion": "2", "managedFields": [], "labels": {"x": "y"}}, "spec": {"egress": []}});
        assert_eq!(
            as_new(object),
            json!({"kind": "NetworkPolicy", "metadata": {"name": "a", "labels": {"x": "y"}}, "spec": {"egress": []}})
        );
    }
}
