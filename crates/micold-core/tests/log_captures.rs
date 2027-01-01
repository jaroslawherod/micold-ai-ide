//! A thread-local log capture that bypasses `support/log_capture.rs` loses lines at random (#3471).

use std::path::Path;

fn scan(dir: &Path, direct: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("source directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan(&path, direct);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("source file");
            if text.contains("subscriber::set_default") || text.contains("subscriber::with_default")
            {
                direct.push(path.display().to_string());
            }
        }
    }
}

#[test]
fn daemon_and_orchestrator_capture_logs_through_the_shared_helper() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut direct = Vec::new();
    for dir in ["micold-daemon", "micold-orchestrator"] {
        for sub in ["src", "tests"] {
            scan(&crates.join(dir).join(sub), &mut direct);
        }
    }
    assert!(
        direct.is_empty(),
        "capture through micold-core/tests/support/log_capture.rs instead: {direct:?}"
    );
}
