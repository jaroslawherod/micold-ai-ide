//! The stand-ins outside the cluster (#3015): `scripts/e2e/e2e-kind-outside.sh` runs them beside the kind node, every address with
//! TLS on 443 (the fake GitHub behind it) and plain HTTP on 80 and 8443.

use std::io::Write;
use std::process::{Output, Stdio};

use crate::fleet::cluster::Cluster;

/// An address the network policy of the daemon pods counts as public.
pub const PUBLIC: &str = "203.0.113.10";
/// One address in each blocked range that no pod, service or node of the cluster is in; the last is the cloud metadata address.
pub const PRIVATE: [&str; 4] = [
    "172.31.255.10",
    "192.168.255.10",
    "100.64.0.10",
    "169.254.169.254",
];
/// The port a daemon pod may reach on [`PUBLIC`], and one it may not.
pub const TLS_PORT: u16 = 443;
pub const OTHER_PORT: u16 = 8443;

/// Where [`trust`] puts the CA's certificate in a pod.
const CA_PATH: &str = "/tmp/micold-outside-ca.crt";

/// The shell commands that clone the fake's repository over TLS and push `branch` to it, with the certificate checked against
/// the CA at `ca`. The fake asks a push for a token that starts with `fake-good`.
fn clone_and_push_script(ca: &str, branch: &str) -> String {
    format!(
        "set -e; export HOME=\"$(mktemp -d)\" GIT_TERMINAL_PROMPT=0; cd \"$HOME\"; \
         g() {{ timeout 60 git -c http.sslCAInfo={ca} -c user.name=e2e -c user.email=e2e@example.test \"$@\"; }}; \
         g clone -q https://x-access-token:fake-good-outside@{PUBLIC}/octo/repo.git work; cd work; test -s README.md; \
         g commit -q --allow-empty -m outside; g push -q origin HEAD:refs/heads/{branch}; \
         test \"$(g ls-remote origin refs/heads/{branch} | cut -f1)\" = \"$(git rev-parse HEAD)\"; rm -rf \"$HOME\""
    )
}

fn succeeded(out: Output, what: &str) -> Result<(), String> {
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{what}: {}: {}{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// Writes the CA of the stand-ins (`MICOLD_E2E_OUTSIDE_CA`) into `container` of `target`, a pod in `pods`' namespace.
fn trust(pods: &Cluster, target: &str, container: &str) -> Result<(), String> {
    let ca = std::env::var("MICOLD_E2E_OUTSIDE_CA")
        .map_err(|_| "MICOLD_E2E_OUTSIDE_CA is not set (outside_up exports it)".to_owned())?;
    let ca = std::fs::read(&ca).map_err(|e| format!("{ca}: {e}"))?;
    let write = format!("cat >{CA_PATH}");
    let mut child = pods
        .kubectl([
            "exec", "-i", target, "-c", container, "--", "sh", "-c", &write,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("kubectl exec {target}: {e}"))?;
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(&ca)
        .map_err(|e| format!("the CA for {target}: {e}"))?;
    let out = child
        .wait_with_output()
        .map_err(|e| format!("kubectl exec {target}: {e}"))?;
    succeeded(out, &format!("writing the CA into {target}"))
}

/// One clone from [`PUBLIC`] over TLS on 443 and one push of `branch` to it, run in `container` of `target`, which has git.
pub fn clone_and_push(
    pods: &Cluster,
    target: &str,
    container: &str,
    branch: &str,
) -> Result<(), String> {
    trust(pods, target, container)?;
    let script = clone_and_push_script(CA_PATH, branch);
    let out = pods
        .exec(target, container, &["sh", "-c", &script])
        .map_err(|e| format!("kubectl exec {target}: {e}"))?;
    succeeded(out, &format!("clone and push from {target}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_addresses_are_those_of_the_script_that_starts_them() {
        let script = include_str!("../../../../scripts/e2e/e2e-kind-outside.sh");
        let line = script
            .lines()
            .find(|l| l.starts_with("OUTSIDE_ADDRESSES="))
            .expect("the script's list");
        assert_eq!(
            line,
            format!(
                "OUTSIDE_ADDRESSES=(\"$OUTSIDE_PUBLIC\" {})",
                PRIVATE.join(" ")
            )
        );
        assert!(script.contains(&format!("\nOUTSIDE_PUBLIC={PUBLIC}\n")));
        for port in [TLS_PORT, OTHER_PORT] {
            assert!(script.contains(&format!("listen {port}")), "{port}");
        }
    }

    #[test]
    fn the_clone_checks_the_certificate_and_the_push_is_read_back() {
        let script = clone_and_push_script("/ca", "one");
        assert!(script.contains("-c http.sslCAInfo=/ca"), "{script}");
        assert!(!script.contains("sslVerify"), "{script}");
        assert!(script.contains("@203.0.113.10/octo/repo.git"), "{script}");
        assert!(
            script.contains("push -q origin HEAD:refs/heads/one"),
            "{script}"
        );
        assert!(
            script.contains("ls-remote origin refs/heads/one"),
            "{script}"
        );
    }
}
