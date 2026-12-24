//! The `micold-daemon` binary entry point (feature 010).
//!
//! Started by the client (feature 028 US1); can also be run directly (`mise run daemon`) when you
//! want it in the foreground. All logic lives in the library so it is testable headlessly.
//!
//! # The process ends by returning, never by exiting
//!
//! [`micold_daemon::run`] returns `Ok(())` when the idle window expires (data-model G5 step 6), and
//! this function then returns normally — so the `#[tokio::main]` runtime shuts down, every `Drop`
//! runs, and the process leaves nothing behind (research R4, lifecycle contract §3.12–3.13). A
//! `std::process::exit` on that path would skip all of it: the bound listener's socket file would
//! stay on disk and each live session's process tree would be orphaned to the machine's init,
//! turning a clean idle stop into exactly the residue the feature exists to avoid.
//!
//! The `exit` on the fatal-error path comes after `start` has already returned and its runtime has
//! already been dropped. It sets a non-zero status for a daemon that could not start; it does not
//! cut a shutdown short. The `status-line` relay exits before any runtime exists (feature 490).

// A release build on Windows opens no console window of its own, for the app or for the daemon it
// starts (feature 030, FR-005). Debug builds keep the console so `cargo run` output stays visible.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    // `orchestrator`: the registry mode (#1724). It hosts no session, so it takes no singleton,
    // settings or log set-up from the daemon below. Anything else is the daemon, unchanged.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match micold_daemon::orchestrator::parse_mode(&args) {
        micold_daemon::orchestrator::Mode::Orchestrator => {
            if let Err(e) = micold_daemon::orchestrator::main(&args[1..]) {
                eprintln!("micold-daemon: orchestrator: {e}");
                std::process::exit(1);
            }
            return;
        }
        micold_daemon::orchestrator::Mode::Listener => {
            if let Err(e) = micold_daemon::listener::main() {
                eprintln!("micold-daemon: listener: {e}");
                std::process::exit(1);
            }
            return;
        }
        micold_daemon::orchestrator::Mode::Daemon => {}
    }
    // `e2e-link idle | register | list`: the kind e2e suites' test daemon (#1981). Same reasons as
    // `orchestrator`: it hosts no session, so it takes no singleton, settings or log set-up.
    if args.first().map(|a| a.as_os_str()) == Some(std::ffi::OsStr::new("e2e-link")) {
        std::process::exit(micold_daemon::e2e_link::main(&args[1..]));
    }
    // `status-line <relay-file>`: Claude Code's status-line command for a session the app started
    // (feature 490, contract S2). Before the runtime, the log and the singleton: the relay is a
    // short-lived child of Claude Code, not a daemon, and must stay silent.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("status-line")) {
        let file = args.next().unwrap_or_default();
        std::process::exit(micold_daemon::status_relay::main(std::path::Path::new(
            &file,
        )));
    }
    // `remote bridge | prune`: the helper the client runs over `ssh` (feature 489). Same reasons as
    // `status-line`: no runtime, log or singleton, and stdout carries only relayed bytes.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("remote")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::remote::main(&rest));
    }
    // `relay --listen <addr> --to <loopback addr>`: the local stack's relay to the API (BUG-2925).
    // Same reasons as `orchestrator`: it hosts no session.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("relay")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::relay::main(&rest));
    }
    // `git-credential <get|store|erase>`: git's credential helper inside a sandbox (feature 1002).
    // Same reasons as `status-line`: no runtime, log or singleton, and stdout is git's answer.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("git-credential")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::git_credential::main(&rest));
    }
    // `session-exec -- <command>`: becomes a session's process (#2816). No runtime, log or
    // singleton: it is the session from here on.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("session-exec")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::session_exec::main(&rest));
    }
    // `enroll --token-file F ...`: enrolls this daemon with an orchestrator (#1729). Same reasons as
    // `status-line`: no runtime of the daemon's, no log or singleton, and stdout carries only the
    // `[orchestrator]` table to paste into `daemon.toml`.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("enroll")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::enroll::main(&rest));
    }
    // `edge --token-file F`: the customer-side tunnel client (#2051). Same reasons as `enroll`.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("edge")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::edge::main(&rest));
    }
    // `config check <file>`: validates a daemon configuration file (#1523). Same reasons as
    // `status-line`: no runtime, log or singleton, and stdout carries only the resolved view.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("config")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::config_check::main(&rest));
    }
    // `ai-key <cli>`: Claude Code's `apiKeyHelper` (#1532). Same reasons as `status-line`: no
    // runtime, log or singleton, and stdout carries only the key.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("ai-key")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::ai_key::main(&rest));
    }
    // `gh-token --cwd <dir>`: the `gh` shim's own call, run fresh on every invocation of `gh`
    // (#1531). Same reasons as `status-line`: no runtime, log or singleton, and stdout carries only
    // the chosen token and host.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("gh-token")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(micold_daemon::gh_shim::main(&rest));
    }
    // No `announce_running` here: the installer's `AppMutex` prompt asks the user to close the app,
    // and a windowless daemon cannot be closed, so setup would never get past it. Setup stops the
    // daemon itself instead, in `[Code] PrepareToInstall` (feature 030, research R12).
    // Started from inside a session, the daemon must not hand its own children that session's mark.
    std::env::remove_var(micold_daemon::worktree_procs::SESSION_CWD_VAR);
    // As a container's PID 1 the daemon leaves an init behind to reap orphans (#2763).
    micold_daemon::init::split_off_if_pid_one();
    if let Ok(exe) = std::env::current_exe() {
        micold_daemon::session_exec::install(exe);
    }
    if let Err(e) = start() {
        let line = format!("micold-daemon: fatal: {e}");
        // A detached daemon (and on Windows, a GUI-subsystem one) has no stderr anyone reads, so
        // the reason it could not start also goes to its log file (feature 030, E6.4).
        append_to_log(&line);
        eprintln!("{line}");
        std::process::exit(1);
    }
}

/// The runtime is built here rather than by `#[tokio::main]` so its end can be bounded: dropping
/// a runtime waits for every blocking task, and an orderly stop abandons a history save that a
/// stuck disk never finishes (feature 041, stop-request contract §4). Everything the stop needs has
/// finished by the time `run` returns, so what is left is given 5 s and then left behind.
fn start() -> std::io::Result<()> {
    // The configuration file (#1524) is read before the runtime has threads: its values reach the
    // process's environment and the settings every later read goes through.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let args = micold_daemon::config_load::parse_args(&args)
        .map_err(|message| std::io::Error::new(std::io::ErrorKind::InvalidInput, message))?;
    let defaults =
        micold_daemon::config_load::DefaultLocations::system(micold_core::paths::data_dir());
    let startup = micold_daemon::config_load::load_startup(
        &args,
        &micold_daemon::settings::process_env,
        &defaults,
    )
    .map_err(std::io::Error::other)?;
    startup.settings.apply_to_process();
    micold_daemon::settings::install(startup.settings);
    let script = startup.file.as_ref().and_then(|f| {
        let plan = f
            .config
            .startup
            .as_ref()
            .map(micold_daemon::startup_script::StartupPlan::from_config)?;
        Some((
            plan,
            f.config.daemon.time_zone.is_some(),
            f.config.daemon.home.is_some(),
        ))
    });
    if let Some(file) = startup.file {
        micold_daemon::config_watch::keep_startup_file(file);
    }
    // Before the runtime has threads: a container daemon runs with the container's home (#1459).
    micold_daemon::state::align_container_home();
    // The start script (#1533) runs here: after the home is settled, before the runtime exists (so
    // `set_var` is sound) and so before anything listens (SC-004).
    if let Some((plan, time_zone_configured, home_configured)) = script {
        let data_dir = micold_core::paths::data_dir().ok_or_else(|| {
            std::io::Error::other("start script: no data directory can be determined")
        })?;
        let report = micold_daemon::startup_script::run(
            &plan,
            &micold_daemon::startup_script::RunContext {
                data_dir: &data_dir,
                time_zone_configured,
                home_configured,
            },
        )
        .map_err(std::io::Error::other)?;
        micold_daemon::startup_script::record_report(report);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(micold_daemon::run());
    runtime.shutdown_timeout(std::time::Duration::from_secs(5));
    result
}

/// Best-effort: a daemon failing to start has nowhere better to report a failure to log.
fn append_to_log(line: &str) {
    micold_daemon::logging::append_line(line);
}
