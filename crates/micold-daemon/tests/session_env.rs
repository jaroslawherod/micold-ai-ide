//! #2175 M15 T103 (US13, FR-044, FR-047, SC-020): a variable of the daemon's environment that is
//! not on the allowlist reaches no session and no setup script; an allowlisted one does; the
//! basics and the daemon-set variables are never lost. Every spawn site starts from
//! `apply_session_base`, so the terminal (`CommandBuilder`) and the structured and setup
//! (`std::process::Command`) paths are checked on the command each builds.
// unix-only: the spawned `env` and the process environment of a Unix daemon.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use micold_core::coordination::work_order::TaskId;
use micold_core::sessions::session::AiCli;
use micold_core::workspaces::project_registry::GitIdentity;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::config_load::LoadedFile;
use micold_daemon::platform::config_watch::ConfigRuntime;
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

/// #2996 (T085, FR-022): a confirmed variable of the project's workers reaches a session, behind what
/// the daemon sets itself, and not the daemon's own environment; the one that the repository sets
/// too is reported.
#[test]
fn a_confirmed_variable_reaches_a_session_and_is_reported_where_the_repository_sets_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    let mut file = micold_core::fleet::worker_file::WorkerFile::default();
    let confirmed = [
        ("CONFIRMED_2996", "a b"),
        ("OTHER_2996", "1"),
        ("MICOLD_TASK_ID", "x"),
    ];
    file.env = confirmed
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .into();
    state.worker_start().given(&file);
    let task = TaskId::new("t2");
    state
        .begin_session_task(&task, "p", None, &[], &[], None, dir.path())
        .unwrap();
    let env = run_env(&state, dir.path());
    assert!(env.contains("CONFIRMED_2996=a b\n"), "{env}");
    assert!(env.contains("MICOLD_TASK_ID=t2\n"), "{env}");
    assert!(std::env::var_os("CONFIRMED_2996").is_none());

    assert_eq!(state.worker_start().report().not_in_effect, None);
    state
        .worker_start()
        .session_starts_in(dir.path(), AiCli::ClaudeCode);
    assert_eq!(state.worker_start().report().not_in_effect, Some(vec![]));
    std::fs::create_dir(dir.path().join(".claude")).unwrap();
    let settings = r#"{"env": {"CONFIRMED_2996": "own", "MINE": "1"}}"#;
    std::fs::write(dir.path().join(".claude/settings.json"), settings).unwrap();
    state
        .worker_start()
        .session_starts_in(dir.path(), AiCli::ClaudeCode);
    let own = state.worker_start().report().not_in_effect.unwrap();
    assert_eq!(own.len(), 1, "{own:?}");
    assert_eq!(own[0].setting, "env:CONFIRMED_2996");

    // Another session that is without it does not say so for this one, and another CLI does not read
    // that file at all.
    let other = tempfile::tempdir().unwrap();
    state
        .worker_start()
        .session_starts_in(other.path(), AiCli::ClaudeCode);
    assert_eq!(state.worker_start().report().not_in_effect, Some(own));
    std::fs::remove_dir_all(dir.path().join(".claude")).unwrap();
    state
        .worker_start()
        .session_starts_in(dir.path(), AiCli::ClaudeCode);
    assert_eq!(state.worker_start().report().not_in_effect, Some(vec![]));
}

/// Only Claude Code reads `.claude/settings.json`: a session of another CLI has the confirmed value.
#[test]
fn a_repositorys_settings_are_reported_for_claude_code_only() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".claude")).unwrap();
    let settings = r#"{"env": {"CONFIRMED_2996": "own"}}"#;
    std::fs::write(dir.path().join(".claude/settings.json"), settings).unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    let mut file = micold_core::fleet::worker_file::WorkerFile::default();
    file.env.insert("CONFIRMED_2996".into(), "1".into());
    state.worker_start().given(&file);
    state
        .worker_start()
        .session_starts_in(dir.path(), AiCli::Codex);
    assert_eq!(state.worker_start().report().not_in_effect, Some(vec![]));
}

/// #3252: a shell and a setup script get `[session.env]` and `[session.secret_env]`, the secret
/// without its trailing newline; `env` wins over `secret_env`, the daemon's variables for the
/// session over both, and both over a confirmed variable of the project's workers.
#[test]
fn the_session_tables_of_the_configuration_reach_a_shell() {
    let dir = tempfile::tempdir().unwrap();
    let secret = |name: &str, text: &str| {
        let file = dir.path().join(name);
        std::fs::write(&file, text).unwrap();
        format!("{name} = '{}'\n", file.display())
    };
    let gone = format!("GONE_3252 = '{}'\n", dir.path().join("none").display());
    let text = format!(
        "schema = 1\n[daemon]\nname = \"d\"\nkind = \"kubernetes\"\n\
         [session.env]\nPLAIN_3252 = \"a b\"\nBOTH_3252 = \"env\"\nCONFIRMED_3252 = \"env\"\n\
         [session.secret_env]\n{}{}{}{gone}",
        secret("SECRET_3252", "s3cr3t\n"),
        secret("BOTH_3252", "secret\n"),
        secret("GIT_AUTHOR_NAME", "from the file\n"),
    );
    let config =
        micold_core::platform::daemon_config::parse(&text, "test.toml").expect("a valid config");
    let state = DaemonState::new(Catalog::ephemeral());
    state.set_config(Arc::new(ConfigRuntime::new(LoadedFile {
        path: "test.toml".into(),
        config,
        hash: "x".into(),
        warnings: Vec::new(),
    })));
    state
        .worker_start()
        .given(&micold_core::fleet::worker_file::WorkerFile {
            env: [("CONFIRMED_3252".to_owned(), "confirmed".to_owned())].into(),
            ..Default::default()
        });

    let env = run_env(&state, dir.path());
    for line in [
        "PLAIN_3252=a b",
        "SECRET_3252=s3cr3t",
        "BOTH_3252=env",
        "CONFIRMED_3252=env",
        "GIT_AUTHOR_NAME=from the file",
    ] {
        assert!(env.lines().any(|l| l == line), "{line}: {env}");
    }
    assert!(!env.contains("GONE_3252"), "{env}");

    let identity = GitIdentity::new("The Author", "a@example.com").unwrap();
    state.remember_project_identity(dir.path(), Some(&identity));
    let env = run_env(&state, dir.path());
    assert!(
        env.lines().any(|l| l == "GIT_AUTHOR_NAME=The Author"),
        "{env}"
    );
}
