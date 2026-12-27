//! #2175 M15 T103 (US13, FR-044, FR-047, SC-020): a variable of the daemon's environment that is
//! not on the allowlist reaches no session and no setup script; an allowlisted one does; the
//! basics and the daemon-set variables are never lost. Every spawn site starts from
//! `apply_session_base`, so the terminal (`CommandBuilder`) and the structured and setup
//! (`std::process::Command`) paths are checked on the command each builds.
// unix-only: the spawned `env` and the process environment of a Unix daemon.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use micold_core::coordination::work_order::TaskId;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::apply_session_base;
use portable_pty::CommandBuilder;

const PROBE: &str = "SECRET_PROBE_2175";
/// Where the images keep the flow framework (#3060).
const SEED: &str = "CLAUDE_CODE_PLUGIN_SEED_DIR";

fn run_env(state: &DaemonState, dir: &Path) -> String {
    let mut cmd = Command::new("env");
    apply_session_base(&mut cmd);
    let out = cmd
        .current_dir(dir)
        .envs(state.shell_env_for(dir))
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_daemons_variables_reach_a_setup_run_only_when_allowlisted() {
    // The only test of this file that touches the process environment.
    std::env::set_var(PROBE, "x-probe-value");
    std::env::set_var(SEED, "/opt/micold-flow/seed");
    let dir = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::ephemeral());

    let plain = run_env(&state, dir.path());
    assert!(!plain.contains(PROBE), "{plain}");
    assert!(plain.contains("PATH="), "the basics stay: {plain}");
    let seed = format!("{SEED}=/opt/micold-flow/seed");
    assert!(
        plain.lines().any(|l| l == seed),
        "a session finds the image's plugins: {plain}"
    );

    let task = TaskId::new("t1");
    state
        .begin_session_task(
            &task,
            "remote:github.com/a/b",
            None,
            &[PROBE.into(), "ABSENT_2175".into()],
            &[],
            None,
            dir.path(),
        )
        .unwrap();
    let allowed = run_env(&state, dir.path());
    assert!(
        allowed.contains(&format!("{PROBE}=x-probe-value")),
        "{allowed}"
    );
    assert!(
        !allowed.contains("ABSENT_2175"),
        "an absent name stays unset"
    );
    assert!(
        allowed.contains("MICOLD_TASK_ID=t1"),
        "daemon-set stays: {allowed}"
    );
    assert_eq!(state.env_received_for(dir.path()), vec![PROBE.to_owned()]);

    state.end_task(&task);
    assert!(!run_env(&state, dir.path()).contains(PROBE));

    // The terminal and structured spawns start from the same base.
    let mut pty = CommandBuilder::new("env");
    apply_session_base(&mut pty);
    assert!(pty.iter_full_env_as_str().all(|(k, _)| k != PROBE));
    assert!(pty.iter_full_env_as_str().any(|(k, _)| k == "PATH"));
    assert!(pty.iter_full_env_as_str().any(|(k, _)| k == SEED));
    let mut structured = Command::new("env");
    apply_session_base(&mut structured);
    let out = structured.output().expect("env runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        !text.contains(PROBE),
        "the daemon's variable leaked: {text}"
    );
    assert!(text.lines().any(|l| l.starts_with("PATH=")), "{text}");
    assert!(text.lines().any(|l| l == seed), "{text}");
    std::env::remove_var(PROBE);
    std::env::remove_var(SEED);
}
