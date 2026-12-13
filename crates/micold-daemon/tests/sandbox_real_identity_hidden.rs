//! #1731 FR-004 (research R3, T002): in a container with the pod's dropped capabilities and the
//! runtime's default seccomp profile, a child restricted with `restrict_identity_dir` cannot read a
//! marker file in the identity directory while the parent can.
//!
//! The test binary runs itself inside the container (`MICOLD_IDENTITY_PROBE_DIR` selects the inner
//! half), so the probe uses the very code the daemon spawns sessions with.
//!
//! Behind `sandbox-real-runtime` (Principle VI: the default suite needs nothing installed).
//!
//! ```text
//! cargo test -p micold-daemon --features sandbox-real-runtime sandbox_real_identity_hidden -- --nocapture
//! ```

#![cfg(all(feature = "sandbox-real-runtime", target_os = "linux"))]

#[path = "support/identity_probe.rs"]
mod identity_probe;
mod sandbox_real_support;

use sandbox_real_support::{dialect, image, runtime_cmd};

const INNER_DIR_ENV: &str = "MICOLD_IDENTITY_PROBE_DIR";
const INNER: &str = "sandbox_real_identity_hidden_inner";

/// The half that runs inside the container: a no-op everywhere else.
#[test]
fn sandbox_real_identity_hidden_inner() {
    let Ok(dir) = std::env::var(INNER_DIR_ENV) else {
        return;
    };
    let identity = std::path::PathBuf::from(&dir);
    let sibling = identity.parent().unwrap().join("other.txt");
    let (parent, child, sibling_ok) = identity_probe::probe(&identity, &sibling);
    println!("PROBE parent={parent} child={child} sibling={sibling_ok}");
    assert!(parent, "the daemon itself must read its key");
    assert!(!child, "the restricted child read the key");
    assert!(sibling_ok, "the restriction hid an ordinary file");
}

#[test]
fn sandbox_real_identity_hidden_in_a_dropped_capability_container() {
    let dir = tempfile::tempdir().unwrap();
    let identity = dir.path().join("identity");
    std::fs::create_dir(&identity).unwrap();
    std::fs::write(identity.join("key.pem"), identity_probe::MARKER).unwrap();
    std::fs::write(dir.path().join("other.txt"), "ordinary").unwrap();
    let exe = std::env::current_exe().unwrap();

    let program = dialect().program;
    let out = runtime_cmd(program)
        .args([
            "run",
            "--rm",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
        ])
        .args(["--entrypoint", "/probe"])
        .arg("-v")
        .arg(format!("{}:/probe:ro,Z", exe.display()))
        .arg("-v")
        .arg(format!("{}:/data:Z", dir.path().display()))
        .args(["-e", &format!("{INNER_DIR_ENV}=/data/identity")])
        .arg(image())
        .args([INNER, "--exact", "--nocapture"])
        .output()
        .unwrap_or_else(|e| panic!("{program} run: {e}"));
    assert!(
        out.status.success(),
        "identity probe failed in the container:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
