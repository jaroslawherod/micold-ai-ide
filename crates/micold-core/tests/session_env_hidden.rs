//! #2395: no test executable sees the daemon, task or git credential variables of the Micold session
//! it runs in. The names the daemon's `git_env` builds are taken from it, so a new one there that
//! `scripts/dev/test-env.sh` does not remove fails here; the others are listed by hand. CI sets marker values on its test step, so a
//! run that lost the cargo runner fails too.

use std::collections::BTreeSet;

use micold_core::access::scoped_credential::git_env::{
    git_env_for_task, session_git_env, SessionGit, CONFIG_ENV, FALLBACK_ENV,
};
use micold_core::access::socket_peers::SOCKET_ENV;

/// Every variable name a session can be handed that names its daemon, task or git credential.
fn session_names() -> BTreeSet<String> {
    let bases = vec!["https://github.example".to_owned()];
    let session = session_git_env(&SessionGit {
        bases: &bases,
        daemon: "micold-daemon",
        config: "/c",
        isolate: true,
        ssh_to_https: true,
        fallback: &["store".to_owned()],
    });
    let task = git_env_for_task(&bases[0], "micold-daemon", true, Some(("a", "a@b")));
    let fixed = [
        CONFIG_ENV,
        FALLBACK_ENV,
        SOCKET_ENV,
        "MICOLD_TASK_ID",
        "MICOLD_TASK_HOST",
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_HOST",
        "GIT_ASKPASS",
        "GIT_SSL_CAINFO",
    ];
    session
        .into_keys()
        .chain(task.into_keys())
        .chain(fixed.into_iter().map(str::to_owned))
        .collect()
}

#[test]
fn a_test_process_sees_no_session_variable() {
    // Names only: a failure must never print a value.
    let seen: Vec<String> = session_names()
        .into_iter()
        .filter(|name| std::env::var_os(name).is_some())
        .collect();
    assert!(
        seen.is_empty(),
        "a test reads these from the host; scripts/dev/test-env.sh must remove them: {seen:?}"
    );
}

#[cfg(unix)]
#[test]
fn the_cargo_runner_removes_every_session_variable() {
    let dir = tempfile::tempdir().unwrap();
    let test_binary = dir.path().join("probe-0123456789abcdef");
    std::os::unix::fs::symlink("/bin/sh", &test_binary).unwrap();
    let names = session_names();

    let out = std::process::Command::new(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/dev/test-env.sh"),
    )
    .arg(&test_binary)
    .args(["-c", "env"])
    .env_clear()
    .env("PATH", std::env::var_os("PATH").unwrap_or_default())
    .envs(names.iter().map(|name| (name, "micold-marker")))
    .output()
    .unwrap();

    assert!(out.status.success(), "{:?}", out.status);
    let left: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(name, _)| names.contains(*name))
        .map(|(name, _)| name.to_owned())
        .collect();
    assert!(left.is_empty(), "test-env.sh let these through: {left:?}");
}
