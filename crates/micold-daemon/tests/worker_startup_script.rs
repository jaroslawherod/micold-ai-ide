//! #2996 (T084, FR-021): the start-up script of a project's workers. How a session waits for it is
//! in `hold_resume.rs`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::fleet::provisioning::worker_file::WorkerFile;
use micold_core::fleet::worker_report::{ScriptReport, ScriptResult, WorkerReport, TAIL_BYTES};
use micold_core::platform::process::pid_is_running;
use micold_core::platform::protocol::hashing::sha256_hex;
use micold_core::platform::protocol::messages::HoldAnswer;
use micold_core::sessions::secret_mask::SecretMask;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::startup_script::{begin, run};

const LIMIT: Duration = Duration::from_secs(20);

fn ran(home: &Path, script: &str, env: &[(&str, &str)]) -> ScriptReport {
    let env: BTreeMap<String, String> = env
        .iter()
        .map(|(name, value)| ((*name).into(), (*value).into()))
        .collect();
    run(script, &env, home, home, LIMIT)
}

#[test]
fn a_script_runs_in_the_home_with_the_variables_and_the_basics() {
    let home = tempfile::tempdir().unwrap();
    let script = "export LATER=1\necho \"$CARGO_HOME\" \"${PATH:+path}\"; echo err >&2\npwd >at\n";
    let report = ran(home.path(), script, &[("CARGO_HOME", "/c x")]);
    assert_eq!(report.result, ScriptResult::Ok, "{report:?}");
    assert_eq!(report.exit_code, Some(0));
    assert_eq!(report.hash, sha256_hex(script.as_bytes()));
    let mut lines: Vec<&str> = report.tail.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["/c x path", "err"]);
    let at = std::fs::read_to_string(home.path().join("at")).unwrap();
    let real = home.path().canonicalize().unwrap();
    assert_eq!(Path::new(at.trim()).canonicalize().unwrap(), real);
    let left: Vec<_> = std::fs::read_dir(home.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "its own file is gone: {left:?}");
}

/// The first line names the program, as when a file is executed; an unknown one is a failure.
#[test]
fn the_first_line_of_a_script_names_its_program() {
    let home = tempfile::tempdir().unwrap();
    let bash = "#!/usr/bin/env bash\nset -o pipefail\na=(1 2)\necho \"${#a[@]}\"\n";
    assert_eq!(ran(home.path(), bash, &[]).tail, "2");
    let options = "#! /bin/sh -e\nfalse\necho not\n";
    let stopped = ran(home.path(), options, &[]);
    assert_eq!((stopped.exit_code, stopped.tail.as_str()), (Some(1), ""));
    let none = ran(home.path(), "#!/not/there\n", &[]);
    assert_eq!((none.result, none.exit_code), (ScriptResult::Failed, None));
    assert!(none.tail.contains("did not start"), "{none:?}");
}

/// SC-007: what has the shape of a secret is masked, also where the end is cut.
#[test]
fn a_failure_has_its_code_and_the_masked_end_of_its_output() {
    let home = tempfile::tempdir().unwrap();
    let script =
        "i=0; while [ $i -lt 300 ]; do echo \"line $i of a long output\"; i=$((i+1)); done\n\
                  echo clone with ghp_0123456789abcdefghijABCDEFGHIJ012345; exit 7\n";
    let report = ran(home.path(), script, &[]);
    assert_eq!(
        (report.result, report.exit_code),
        (ScriptResult::Failed, Some(7))
    );
    assert!(report.tail.len() <= TAIL_BYTES);
    assert!(report.tail.contains("line 299") && !report.tail.contains("line 5 "));
    assert!(!report.tail.contains("ghp_0123"), "{}", report.tail);
}

/// SC-007: the orchestrator masks the secrets that it knows by their whole text, so the daemon cuts
/// none of them in two: not at the begin of the end that it keeps, and not in a long line.
#[test]
fn a_known_secret_across_a_cut_leaves_no_part() {
    let home = tempfile::tempdir().unwrap();
    let secret = "plainknownvalue";
    let mut mask = SecretMask::default();
    mask.add(&SecretToken::new(secret));
    for at in [TAIL_BYTES - 8, TAIL_BYTES - 1] {
        let fill = "x".repeat(at);
        for script in [
            format!("echo '{secret} {fill}'\n"),
            format!("echo 'a {secret}'; echo '{fill}'\n"),
            format!("echo '{fill} {secret} b'\n"),
            format!("echo '{fill}{secret}'\n"),
        ] {
            let told = WorkerReport {
                script: Some(ran(home.path(), &script, &[])),
                ..WorkerReport::default()
            };
            let tail = told.masked(&mask).script.unwrap().tail;
            assert!(!tail.contains("known") && !tail.contains("value"), "{tail}");
            assert!(!tail.contains("plain"), "{tail}");
        }
    }
}

/// SC-007: a private key is many lines, and no line of its body has a shape.
#[test]
fn a_printed_private_key_is_not_in_the_output() {
    let home = tempfile::tempdir().unwrap();
    let body = "echo b3BlbnNzaC1r; ".repeat(250);
    let (begin, end) = (
        "echo '-----BEGIN PRIVATE KEY-----'",
        "echo '-----END PRIVATE KEY-----'",
    );
    for script in [
        format!("echo before; {begin}; {body} {end}; echo after"),
        format!(
            "echo before; {begin}; echo b3BlbnNzaC1r; echo other >&2; {body} {end}; echo after"
        ),
        // Only its end is printed, as by `tail`.
        format!("{body} {end}; echo after"),
        // It is cut off: what follows may be a part of it.
        format!("echo after; {begin}; echo b3BlbnNzaC1r"),
    ] {
        let tail = ran(home.path(), &script, &[]).tail;
        assert!(!tail.contains("b3Blb") && tail.contains("after"), "{tail}");
    }
}

/// The whole process group of the script ends at the limit.
#[test]
fn a_script_over_its_time_is_ended_with_what_it_started() {
    let home = tempfile::tempdir().unwrap();
    let script = "sleep 300 & echo $! >child; echo waits; wait\n";
    let limit = Duration::from_millis(700);
    let began = Instant::now();
    let report = run(script, &BTreeMap::new(), home.path(), home.path(), limit);
    assert!(began.elapsed() < LIMIT);
    assert_eq!(
        (report.result, report.exit_code, report.tail.as_str()),
        (ScriptResult::TimedOut, None, "waits")
    );
    assert!(report.duration_ms >= 700);
    let child = std::fs::read_to_string(home.path().join("child")).unwrap();
    let child: i32 = child.trim().parse().unwrap();
    let until = Instant::now() + LIMIT;
    while pid_is_running(child) {
        assert!(Instant::now() < until, "its child still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The two holds are apart: neither ends the other, and the orchestrator can take its own while the
/// script runs, since nothing works.
#[tokio::test(flavor = "multi_thread")]
async fn the_hold_of_the_script_and_the_one_of_the_orchestrator_are_apart() {
    let dir = tempfile::tempdir().unwrap();
    let (go, waits) = (dir.path().join("go"), dir.path().join("waits"));
    let script = format!(
        "echo x >>{}\nwhile [ ! -e {} ]; do sleep 0.02; done\nexit 3\n",
        waits.display(),
        go.display()
    );
    let file = WorkerFile {
        startup_script: Some(script),
        settings_source: Some("values".into()),
        ..WorkerFile::default()
    };
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    begin(&state, file, LIMIT);
    assert!(state.script_runs() && !state.turns_held());
    let told = state.worker_start().report();
    assert_eq!(told.settings_source.as_deref(), Some("values"));
    assert_eq!(told.script, None);
    assert_eq!(state.hold_turns(), HoldAnswer::Held);
    state.release_turns();
    assert!(state.script_runs() && !state.turns_held());
    let mut free = Box::pin(state.turns_free());
    let early = tokio::time::timeout(Duration::from_millis(100), &mut free).await;
    assert!(early.is_err(), "the script runs");
    assert_eq!(state.hold_turns(), HoldAnswer::Held);
    std::fs::write(&go, "").unwrap();
    tokio::time::timeout(LIMIT, state.script_over())
        .await
        .unwrap();
    let early = tokio::time::timeout(Duration::from_millis(100), &mut free).await;
    assert!(
        early.is_err() && state.turns_held(),
        "the orchestrator holds"
    );
    state.release_turns();
    tokio::time::timeout(LIMIT, free).await.unwrap();
    let report = state.worker_start().report().script.unwrap();
    assert_eq!(report.exit_code, Some(3));
    assert_eq!(std::fs::read_to_string(&waits).unwrap(), "x\n", "once");
}
