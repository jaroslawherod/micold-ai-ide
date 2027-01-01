//! A test file nobody wired into `tests/main.rs` or `Cargo.toml` would never run (#1631).

use std::path::Path;

use crate::test_wiring;

#[test]
fn every_test_file_is_wired() {
    test_wiring::assert_wired(env!("CARGO_MANIFEST_DIR"));
}

/// CI's `client e2e real` job and `mise run client-e2e-real` run the `*_in_the_browser` tests of these two
/// targets only, so one written anywhere else would never run (#3316).
#[test]
fn every_browser_test_is_run_by_ci() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let targets = ["orchestrator", "hold_and_first"]
        .map(|target| root.join("crates/micold-orchestrator/tests").join(target));
    let mut outside = Vec::new();
    let mut dirs = vec![root.join("crates")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).expect("a directory of the crates") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !targets.iter().any(|target| path.starts_with(target))
                && std::fs::read_to_string(&path)
                    .expect("a source file")
                    .lines()
                    .any(|line| line.starts_with("async fn ") && line.contains("_in_the_browser()"))
            {
                outside.push(path);
            }
        }
    }
    assert!(outside.is_empty(), "CI does not run these: {outside:?}");

    let run = "--test orchestrator --test hold_and_first -- --ignored --test-threads=1";
    for file in [".github/workflows/ci.yml", "mise.toml"] {
        let text = std::fs::read_to_string(root.join(file)).expect(file);
        assert!(text.contains(run), "{file} does not run both targets");
    }
}
