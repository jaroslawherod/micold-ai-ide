//! What git's stderr says about a failed clone (feature 686, FR-007). Pure: the clone itself is the
//! daemon's (`micold-daemon::workspaces::repo_clone`).

use crate::platform::protocol::messages::CloneFailureWire;

impl CloneFailureWire {
    /// Classify git's stderr. Authentication is looked for first: a refused key also prints
    /// "Could not read from remote repository".
    pub fn classify(stderr: &str) -> Self {
        let lower = stderr.to_lowercase();
        let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
        if has(&[
            "authentication failed",
            "could not read username",
            "could not read password",
            "terminal prompts disabled",
            "permission denied (publickey",
            "host key verification failed",
            "http basic: access denied",
        ]) {
            CloneFailureWire::AuthRequired
        } else if has(&["no space left on device", "disk quota exceeded"]) {
            CloneFailureWire::DiskFull
        } else if has(&[
            "could not resolve host",
            "connection timed out",
            "connection refused",
            "network is unreachable",
            "unable to access",
        ]) {
            CloneFailureWire::Unreachable
        } else {
            CloneFailureWire::Other(stderr.trim().to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_stderr_classifies_as_the_contract_says() {
        let cases = [
            (
                "fatal: could not read Username for 'https://h': terminal prompts disabled",
                CloneFailureWire::AuthRequired,
            ),
            (
                "git@h: Permission denied (publickey).\nfatal: Could not read from remote repository.",
                CloneFailureWire::AuthRequired,
            ),
            (
                "error: unable to write file: No space left on device",
                CloneFailureWire::DiskFull,
            ),
            (
                "fatal: unable to access 'https://h/r.git/': Could not resolve host: h",
                CloneFailureWire::Unreachable,
            ),
            ("fatal: weird\n", CloneFailureWire::Other("fatal: weird".into())),
        ];
        for (stderr, failure) in cases {
            assert_eq!(CloneFailureWire::classify(stderr), failure, "{stderr}");
        }
    }
}
