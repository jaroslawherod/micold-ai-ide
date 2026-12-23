//! §B.4 of the quickstart — the limits, enforced against a **real session** (FR-016).
//!
//! `argv.rs` already asserts that the right flag with the right unit is produced for each supported
//! limit, and that no flag is produced for one the runtime cannot enforce. What it cannot assert is
//! the thing the limit exists for: that a session which asks for more than its share is stopped, and
//! that stopping it does not take the daemon — or the machine — with it.
//!
//! That distinction is not pedantic. A memory limit is enforced by the kernel's OOM killer against
//! the whole cgroup, and the process it picks is *its* choice, not ours. "The flag was passed" and
//! "the runaway process died rather than the daemon" are different claims, and only the second is
//! FR-016.
//!
//! Behind `sandbox-real-runtime` (Principle VI: the default suite needs nothing installed).
//!
//! ```text
//! cargo test -p micold-daemon --features sandbox-real-runtime sandbox_real_limits -- --nocapture
//! ```

#![cfg(all(feature = "sandbox-real-runtime", unix))]

mod sandbox_real_support;

use std::path::Path;
use std::time::Duration;

use sandbox_real_support::{
    cli_out, input_serial, memory_kill_evidence, oom_kills, open_session, seed, start_sandbox,
    view_session, wait_for_accept, SandboxSpec, Terminal,
};

const CONTAINER: &str = "micold-limits-probe";
const NETWORK: &str = "micold-limits-probe-net";
/// Not 7727, and not any other probe's port: these tests may run beside each other.
const PORT: u16 = 17732;

/// Small enough that one allocation passes it in well under a second, large enough that the daemon,
/// a shell and the page cache of what they read fit inside it with room to spare — if the daemon
/// itself could not run in this much, the test would be measuring the wrong death. 256 MiB left no
/// such room on CI runners (#2834): the cgroup sat at its limit and the kernel killed the session's
/// shell before the probe ran.
const MEMORY_MIB: u64 = 512;
/// What the session tries to allocate. Twice the cap, in one string, so there is no gradual growth
/// for the kernel to reclaim its way out of.
const ASK_MIB: u64 = 1024;
/// What the probe prints when it got the memory it asked for. Spelled whole nowhere in
/// [`probe_command`]: the shell echoes what is typed, so the echo alone would read as a success
/// (#2855).
const ALLOCATED: &str = "ALLOCATED";

/// The command typed into the session to ask for `mib` MiB.
///
/// Perl rather than a shell loop: one allocation of a known size, refused or killed at once,
/// instead of a growth curve whose timing depends on the machine.
///
/// `$x`, not `\$x`. The daemon writes the typed bytes to a PTY and the shell is the one
/// expanding, but the program is inside single quotes, where `sh` expands nothing — so the
/// escape did not protect `$x`, it handed perl a literal backslash, and `\$x = ...` is a fatal
/// compile error. This passed for the whole of feature 027 because perl *constant-folds*
/// `"A" x 536870912` while compiling: the 512 MiB allocation happens before the error can be
/// reported, so under a working limit the process is killed and the screen shows exactly what
/// the test asks for. It surfaced the moment the limit was not enforced (T098), which is the
/// one run where this probe had to be trustworthy.
fn probe_command(mib: u64) -> String {
    let (head, tail) = ALLOCATED.split_at(ALLOCATED.len() / 2);
    format!("perl -e '$x = \"A\" x ({mib} * 1024 * 1024); print \"{head}\" . \"{tail}\\n\"'")
}

/// #2855: the shell echoes the probe as it is typed, so when nothing answers, the screen holds the
/// command and no output. That must not read as a successful allocation. Needs no container.
#[test]
fn sandbox_real_limits_probe_output_is_not_its_echo() {
    // The command on screen, the probe having printed nothing.
    let screen = format!("$ {} 2>&1", probe_command(ASK_MIB));
    assert!(
        !screen.contains(ALLOCATED),
        "the echo of the command reads as a successful allocation: {screen}"
    );
    // One that is allowed to allocate still says so.
    let out = std::process::Command::new("sh")
        .args(["-c", &probe_command(1)])
        .output()
        .expect("run the probe");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{ALLOCATED}\n")
    );
}

/// The memory limit as `argv::budget_args` passes it, plus the swap flag it does not pass.
///
/// `--memory-swap` equal to `--memory` is what makes this a *memory* limit rather than a swap
/// limit: Docker's default is twice the memory, so without it a 1 GiB allocation under a 512 MiB
/// cap succeeds — slowly, on disk — and the test proves nothing while looking like it passed.
/// The production argv does not pass it, so the failure it prevents is the test's, not the
/// application's: see the note in `evidence/us4-limits.md`.
fn memory_flags() -> Vec<String> {
    vec![
        "--memory".into(),
        format!("{MEMORY_MIB}m"),
        "--memory-swap".into(),
        format!("{MEMORY_MIB}m"),
    ]
}

/// What the session's shell prints for `echo still-here`, or nothing if it never answers.
///
/// The session is viewed again before each attempt: a shell the daemon replaced (after its backoff)
/// is a new process, and the stream opened on the old one says nothing about it (#2855).
async fn answers_again(term: &mut Terminal<'_>, project: &Path) -> String {
    for _ in 0..6 {
        view_session(term.conn, project, term.session).await;
        if let Some(out) = term
            .try_run_within("echo still-here", Duration::from_secs(10))
            .await
        {
            return out;
        }
    }
    String::new()
}

#[tokio::test]
async fn sandbox_real_limits_stop_the_session_not_the_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let session = seed(&data, &project, "limits");

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let daemon_log = data.join("micold-ai-ide").join("micold-daemon.log");

    // The limit is set when the container is created, as in the next test, and not applied to the
    // running one with `update`: lowering a limit under a daemon that has just started makes the
    // kernel reclaim and, failing that, kill inside the cgroup on the spot. CI's failures all show the
    // session's first shell dying 0.2 s after it started and the probe going unanswered (#2834).
    let flags = memory_flags();
    let _sandbox = start_sandbox(&SandboxSpec {
        container: CONTAINER,
        network: NETWORK,
        port: PORT,
        data_home: &data,
        project: &project,
        home: &home,
        survive_logout: false,
        extra: &flags,
    });
    let (mut conn, catalog) = wait_for_accept(PORT).await;

    // The limit reached the container, not just the argv (FR-015) -------------------------------
    let enforced = cli_out(&["inspect", "-f", "{{.HostConfig.Memory}}", CONTAINER]);
    assert_eq!(
        enforced,
        (MEMORY_MIB * 1024 * 1024).to_string(),
        "the runtime must report the limit it was asked for, in bytes"
    );

    let serial = input_serial(&catalog, session);
    let screen = open_session(&mut conn, &project, session, &daemon_log).await;
    let mut term = Terminal::new(&mut conn, session, screen, CONTAINER, &daemon_log, serial);

    // A session cannot exceed the memory it was given (FR-016) ----------------------------------
    let probe = probe_command(ASK_MIB);
    match term.try_run_within(&probe, Duration::from_secs(30)).await {
        // The usual end: the kernel killed perl, the shell reported it and answered.
        Some(out) => {
            assert!(
                !out.contains(ALLOCATED),
                "a session allocated {ASK_MIB} MiB under a {MEMORY_MIB} MiB limit; got:\n{out}"
            );
            // Named, not merely non-empty. `!contains(ALLOCATED)` on its own is satisfied by a
            // command that never ran at all — a missing interpreter, a quoting mistake, a session
            // that dropped the input — so the probe has to show the shape of a death for its
            // passing to mean anything.
            eprintln!("the session's account of the limit being reached:\n{out}");
            let died = out.contains("Killed") || out.to_lowercase().contains("out of memory");
            assert!(
                died,
                "the session must show the process being stopped, not merely fail to print its \
                 success line — a silent absence is indistinguishable from a command that never \
                 ran; got:\n{out}"
            );
        }
        // The other end, in about one run in three on CI (#2834): the memory perl held is not
        // free the instant it is killed, the daemon's next allocation meets the limit again, and
        // the kernel's second victim is the session's shell (`oom_score_adj` +500, #2776), so
        // nothing answers. That is still the limit stopping the session and not the daemon, which
        // is the claim; what is left to show is that the kernel did it and the session comes back.
        None => {
            let kills = oom_kills(CONTAINER);
            assert!(
                kills >= 1,
                "the probe got no answer and the kernel killed nothing, so the command never ran or \
                 the session is stuck for another reason; screen:\n{}\n{}",
                term.screen.all(),
                memory_kill_evidence(CONTAINER)
            );
            assert!(
                !term.screen.all().contains(ALLOCATED),
                "a session allocated {ASK_MIB} MiB under a {MEMORY_MIB} MiB limit"
            );
            eprintln!("the shell was stopped with the process (oom_kill={kills}); waiting for it");
        }
    }

    // …and the session it happened in works again: the shell answers, as it does once the daemon has
    // replaced one the kernel took with the process.
    let alive = answers_again(&mut term, &project).await;
    assert!(
        alive.contains("still-here"),
        "the session must survive one of its processes being stopped; got:\n{alive}\n{}",
        memory_kill_evidence(CONTAINER)
    );

    // …and so does the daemon: the same process as before, still answering, and a second
    // connection to it (FR-035's premise) -----------------------------------------------------
    let log = std::fs::read_to_string(&daemon_log).unwrap_or_default();
    assert_eq!(
        log.matches("micold-daemon starting").count(),
        1,
        "the daemon must not have been killed and started again; log:\n{log}"
    );
    assert_eq!(
        cli_out(&["inspect", "-f", "{{.State.Running}}", CONTAINER]),
        "true",
        "the container must still be running after the limit was reached"
    );
    let (_second, _) = wait_for_accept(PORT).await;
}

/// The third §B.4 box: change a limit, restart the sandbox, confirm it took effect.
///
/// Restart as the application performs it — the container is *recreated*, because a limit is fixed
/// at creation and `docker start` on the old one would silently keep the old value. That is the
/// failure this asserts against: a settings change that appears to apply and does not.
#[tokio::test]
async fn sandbox_real_limits_change_only_by_recreating_the_container() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    seed(&data, &project, "limits-change");

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());

    let container = "micold-limits-change";
    let network = "micold-limits-change-net";
    let port = 17733;
    let first = vec!["--memory".to_string(), "256m".to_string()];
    let sandbox = start_sandbox(&SandboxSpec {
        container,
        network,
        port,
        data_home: &data,
        project: &project,
        home: &home,
        survive_logout: false,
        extra: &first,
    });
    assert_eq!(
        cli_out(&["inspect", "-f", "{{.HostConfig.Memory}}", container]),
        (256u64 * 1024 * 1024).to_string()
    );
    drop(sandbox);

    let second = vec!["--memory".to_string(), "512m".to_string()];
    let _sandbox = start_sandbox(&SandboxSpec {
        container,
        network,
        port,
        data_home: &data,
        project: &project,
        home: &home,
        survive_logout: false,
        extra: &second,
    });
    assert_eq!(
        cli_out(&["inspect", "-f", "{{.HostConfig.Memory}}", container]),
        (512u64 * 1024 * 1024).to_string(),
        "a changed limit must be in force after the sandbox is restarted"
    );

    // The daemon still comes up under the new limit — a limit that takes effect by making the
    // sandbox unstartable is not an improvement.
    let (_conn, _) = wait_for_accept(port).await;
}

/// The profile budget of US2 #1 / SC-006: two CPUs and 4 GiB, as `argv::budget_args` passes them,
/// are what the runtime reports, and the daemon still comes up under them.
#[tokio::test]
async fn sandbox_real_limits_report_the_profiles_cpu_and_memory() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    seed(&data, &project, "limits-profile");

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let container = "micold-limits-profile";
    let network = "micold-limits-profile-net";
    let port = 17734;
    let flags = vec![
        "--cpus".to_string(),
        "2.000".to_string(),
        "--memory".to_string(),
        "4096m".to_string(),
    ];
    let _sandbox = start_sandbox(&SandboxSpec {
        container,
        network,
        port,
        data_home: &data,
        project: &project,
        home: &home,
        survive_logout: false,
        extra: &flags,
    });
    assert_eq!(
        cli_out(&["inspect", "-f", "{{.HostConfig.NanoCpus}}", container]),
        "2000000000"
    );
    assert_eq!(
        cli_out(&["inspect", "-f", "{{.HostConfig.Memory}}", container]),
        (4096u64 * 1024 * 1024).to_string()
    );
    let (_conn, _) = wait_for_accept(port).await;
}
