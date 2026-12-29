//! What the binary does when it hosts sessions: the daemon itself and the short-lived helper
//! commands its sessions and clients run. `main` picks this unless it is asked for a mode of the
//! orchestrator.

/// Runs the helper command the arguments name, or the daemon.
pub fn main() {
    // `status-line <relay-file>`: Claude Code's status-line command for a session the app started
    // (feature 490, contract S2). Before the runtime, the log and the singleton: the relay is a
    // short-lived child of Claude Code, not a daemon, and must stay silent.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("status-line")) {
        let file = args.next().unwrap_or_default();
        std::process::exit(crate::sessions::status_relay::main(std::path::Path::new(
            &file,
        )));
    }
    // `relay --listen <addr> --to <loopback addr>`: the local stack's relay to the API (BUG-2925).
    // Same reasons as `status-line`: it hosts no session.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("relay")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::fleet::relay::main(&rest));
    }
    // `git-credential <get|store|erase>`: git's credential helper inside a session (feature 1002).
    // Same reasons as `status-line`: no runtime, log or singleton, and stdout is git's answer.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("git-credential")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::access::git_credential::main(&rest));
    }
    // `session-exec -- <command>`: becomes a session's process (#2816). No runtime, log or
    // singleton: it is the session from here on.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("session-exec")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::sessions::session_exec::main(&rest));
    }
    // `hook-guard <file>`: runs an added hook of a project's workers (#2996). Same reasons as
    // `status-line`: no runtime, log or singleton, and stdout is the hook's answer.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("hook-guard")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::platform::runtime::hook_guard(&rest));
    }
    // `enroll --token-file F ...`: enrolls this daemon with an orchestrator (#1729). Same reasons as
    // `status-line`: no runtime of the daemon's, no log or singleton, and stdout carries only the
    // `[orchestrator]` table to paste into `daemon.toml`.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("enroll")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::access::enroll::main(&rest));
    }
    // `edge --token-file F`: the customer-side tunnel client (#2051). Same reasons as `enroll`.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("edge")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::fleet::edge::main(&rest));
    }
    // `config check <file>`: validates a daemon configuration file (#1523). Same reasons as
    // `status-line`: no runtime, log or singleton, and stdout carries only the resolved view.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("config")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::platform::config_check::main(&rest));
    }
    // `ai-key <cli>`: Claude Code's `apiKeyHelper` (#1532). Same reasons as `status-line`: no
    // runtime, log or singleton, and stdout carries only the key.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("ai-key")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::access::ai_key::main(&rest));
    }
    // `gh-token --cwd <dir>`: the `gh` shim's own call, run fresh on every invocation of `gh`
    // (#1531). Same reasons as `status-line`: no runtime, log or singleton, and stdout carries only
    // the chosen token and host.
    let mut args = std::env::args_os().skip(1);
    // `token-use-check <conversation.jsonl> [--sizes]` (#3141): prints what the analysis makes of
    // a recorded conversation and exits. It reads the files alone: no runtime, log or singleton.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("token-use-check")) {
        let rest: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
        std::process::exit(crate::platform::runtime::token_use_check(&rest));
    }
    if args.next().as_deref() == Some(std::ffi::OsStr::new("gh-token")) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::access::gh_shim::main(&rest));
    }
    // `agent-tools <arguments>`: the `micold` command of a session's shell (#3180). Same reasons as
    // `status-line`: no runtime, log or singleton, and stdout carries only the tool's result.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new(crate::platform::mcp::command::MODE)) {
        let rest: Vec<std::ffi::OsString> = args.collect();
        std::process::exit(crate::platform::mcp::command::main(&rest));
    }
    // No `announce_running` here: the installer's `AppMutex` prompt asks the user to close the app,
    // and a windowless daemon cannot be closed, so setup would never get past it. Setup stops the
    // daemon itself instead, in `[Code] PrepareToInstall` (feature 030, research R12).
    // Started from inside a session, the daemon must not hand its own children that session's mark.
    std::env::remove_var(crate::sessions::worktree_procs::SESSION_CWD_VAR);
    // Nor that session's binding to its tool server (#3180).
    std::env::remove_var(micold_core::platform::mcp::command::BINDING_VAR);
    // As a container's PID 1 the daemon leaves an init behind to reap orphans (#2763).
    crate::platform::init::split_off_if_pid_one();
    if let Ok(exe) = std::env::current_exe() {
        crate::sessions::session_exec::install(exe);
    }
    if let Err(fatal) = start() {
        let line = format!("micold-daemon: fatal: {}", fatal.message);
        // A detached daemon (and on Windows, a GUI-subsystem one) has no stderr anyone reads, so
        // the reason it could not start also goes to its log file (feature 030, E6.4).
        append_to_log(&line);
        eprintln!("{line}");
        std::process::exit(fatal.code);
    }
}

/// Why the daemon did not start, and the code it exits with.
struct Fatal {
    code: i32,
    message: String,
}

impl Fatal {
    /// The configuration asks for something this build does not support: exit code 2, before
    /// anything is bound (contracts/daemon-startup.md of #2492).
    fn unsupported(message: String) -> Self {
        Self { code: 2, message }
    }
}

impl From<std::io::Error> for Fatal {
    fn from(error: std::io::Error) -> Self {
        Self {
            code: 1,
            message: error.to_string(),
        }
    }
}

/// Refuses a settings file that still holds a retired key (#2492, FR-018). A daemon that is about to
/// go stateless deletes the file instead of reading it, so it is not asked to migrate it.
fn refuse_retired_settings(
    config: &micold_core::platform::daemon_config::DaemonConfig,
) -> Result<(), Fatal> {
    let Some(data_dir) = micold_core::platform::paths::data_dir() else {
        return Ok(());
    };
    let orchestrated = crate::fleet::orchestrator_link::orchestrated(config);
    let retiring = micold_core::trackers::github_tokens::dir()
        .is_some_and(|tokens| crate::fleet::stateless::due(&tokens, orchestrated));
    if retiring {
        return Ok(());
    }
    micold_core::platform::settings::retired_settings_refusal(&data_dir.join("settings.json"))
        .map_or(Ok(()), |message| Err(Fatal::unsupported(message)))
}

/// The runtime is built here rather than by `#[tokio::main]` so its end can be bounded: dropping
/// a runtime waits for every blocking task, and an orderly stop abandons a history save that a
/// stuck disk never finishes (feature 041, stop-request contract §4). Everything the stop needs has
/// finished by the time `run` returns, so what is left is given 5 s and then left behind.
fn start() -> Result<(), Fatal> {
    // The configuration file (#1524) is read before the runtime has threads: its values reach the
    // process's environment and the settings every later read goes through.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let args = crate::platform::config_load::parse_args(&args).map_err(Fatal::unsupported)?;
    let defaults = crate::platform::config_load::DefaultLocations::system(
        micold_core::platform::paths::data_dir(),
    );
    let startup = crate::platform::config_load::load_startup(
        &args,
        &crate::platform::settings::process_env,
        &defaults,
    )
    .map_err(|error| {
        if error.unsupported_runtime() {
            Fatal::unsupported(error.to_string())
        } else {
            std::io::Error::other(error).into()
        }
    })?;
    startup.settings.apply_to_process();
    crate::platform::settings::install(startup.settings);
    let file = startup.file;
    let script = {
        file.config.startup.as_ref().map(|table| {
            (
                crate::platform::startup_script::StartupPlan::from_config(table),
                file.config.daemon.time_zone.is_some(),
                file.config.daemon.home.is_some(),
            )
        })
    };
    // Before the runtime has threads: the daemon runs with `daemon.home` (#1459).
    crate::platform::state::align_home();
    // After the home is settled: with no `data_dir`, the settings file is found under it.
    refuse_retired_settings(&file.config)?;
    crate::platform::config_watch::keep_startup_file(file);
    // The start script (#1533) runs here: after the home is settled, before the runtime exists (so
    // `set_var` is sound) and so before anything listens (SC-004).
    if let Some((plan, time_zone_configured, home_configured)) = script {
        let data_dir = micold_core::platform::paths::data_dir().ok_or_else(|| {
            std::io::Error::other("start script: no data directory can be determined")
        })?;
        let report = crate::platform::startup_script::run(
            &plan,
            &crate::platform::startup_script::RunContext {
                data_dir: &data_dir,
                time_zone_configured,
                home_configured,
            },
        )
        .map_err(std::io::Error::other)?;
        crate::platform::startup_script::record_report(report);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(crate::run());
    runtime.shutdown_timeout(std::time::Duration::from_secs(5));
    Ok(result?)
}

/// Best-effort: a daemon failing to start has nowhere better to report a failure to log.
fn append_to_log(line: &str) {
    crate::platform::logging::append_line(line);
}
