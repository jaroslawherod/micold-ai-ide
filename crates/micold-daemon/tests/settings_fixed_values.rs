//! #2999 FR-006: what used to be a setting is a fixed value, whatever an older file says.
//!
//! The service starts on a settings file an older daemon wrote with every removed setting at a value
//! other than the fixed one, and the test reads what its sessions are started with.

// unix-only: the stand-in CLIs are `#!/bin/sh` scripts, and `HOME`/`XDG_DATA_HOME` keep the Pi component out of the user's own data directory, which the Windows known folders ignore
#![cfg(unix)]

#[path = "support/conn.rs"]
mod conn;
#[path = "support/mcp.rs"]
mod mcp;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mcp::{serve_tool_server, session, sid, state_over, wait_until};
use micold_core::sessions::plan_usage::{LimitWindow, UsageReading};
use micold_core::sessions::session::{AiCli, TerminalMode};
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::sessions::history::capture;

/// Written by a daemon of protocol 132 with every removed setting away from its default.
const OLD: &str =
    include_str!("../../micold-orchestrator/tests/fixtures/daemon_v132/settings.json");

/// More lines than the old file's 500 and the fixed 10 000.
const PRINTED: usize = 12_000;

/// A CLI that records its arguments in `<bin>/<command>.launch`, prints [`PRINTED`] lines and then
/// waits on its terminal.
fn install(bin: &Path, cli: AiCli) {
    let command = cli.provider().command();
    let path = bin.join(command);
    let launch = bin.join(format!("{command}.launch"));
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" > '{}'\nseq 1 {PRINTED}\necho end-of-lines\ncat > /dev/null\n",
            launch.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// One test, because it changes process-wide variables.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_old_settings_file_changes_none_of_the_fixed_values() {
    let dirs = tempfile::tempdir().unwrap();
    let [bin, home, one, two, store] = ["bin", "home", "one", "two", "store"].map(|name| {
        let dir = dirs.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        dir
    });
    install(&bin, AiCli::ClaudeCode);
    install(&bin, AiCli::Pi);
    let mut path = vec![bin.clone()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    std::env::set_var("PATH", std::env::join_paths(path).unwrap());
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_DATA_HOME", home.join("data"));
    std::env::remove_var("CLAUDE_CONFIG_DIR");
    std::env::set_var("PI_CODING_AGENT_DIR", home.join("pi"));
    std::fs::write(store.join("settings.json"), OLD).unwrap();

    let (claude, pi) = (sid(1), sid(2));
    let state = state_over(
        vec![
            (
                one,
                false,
                vec![session(
                    claude,
                    None,
                    TerminalMode::AiCli,
                    AiCli::ClaudeCode,
                )],
            ),
            (
                two,
                false,
                vec![session(pi, None, TerminalMode::AiCli, AiCli::Pi)],
            ),
        ],
        &store,
    );
    serve_tool_server(&state, store.join("mcp")).await;

    // The kept settings of the same file do apply, so the file was read.
    let (_client, settings) = conn::connect_with_settings(&state).await;
    assert!(!settings.save_terminal_history && settings.jira_enabled);
    assert_eq!(settings.default_ai_cli, AiCli::ClaudeCode);
    assert!(settings.plan_usage_enabled);

    state.start_session(claude, LaunchMode::Fresh).unwrap();
    state.start_session(pi, LaunchMode::Fresh).unwrap();
    let launched = |cli: AiCli| {
        std::fs::read_to_string(bin.join(format!("{}.launch", cli.provider().command())))
            .unwrap_or_default()
    };
    let lines = |id| capture(&state.primary_pty(id).unwrap().term().lock()).lines;
    let all_printed = wait_until(Duration::from_secs(20), || {
        lines(claude)
            .iter()
            .any(|line| line.text.contains("end-of-lines"))
    })
    .await;
    assert!(all_printed, "the stand-in printed all its lines");

    // The tool server is bound to a session, and Pi's activity component is loaded.
    let args = launched(AiCli::ClaudeCode);
    assert!(args.contains("--mcp-config"), "{args}");
    assert!(wait_until(Duration::from_secs(10), || !launched(AiCli::Pi).is_empty()).await);
    let args = launched(AiCli::Pi);
    assert!(args.contains("-e "), "{args}");

    // 10 000 lines beside the ones on screen.
    let kept = lines(claude).len();
    assert!((10_000..10_300).contains(&kept), "{kept} lines are kept");

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let reading = UsageReading {
        windows: vec![LimitWindow {
            key: "five_hour".into(),
            used_tenths: 500,
            resets_at: Some(now + 3600),
        }],
        obtained_at: now,
    };
    assert!(state.note_plan_usage(claude, reading.clone()));
    assert_eq!(
        state.welcome_plan_usage().map(|kept| kept.windows),
        Some(reading.windows)
    );

    for id in [claude, pi] {
        let _ = state.live_session(id).unwrap().kill();
    }
}
