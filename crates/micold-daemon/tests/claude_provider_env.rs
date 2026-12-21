//! #1952 (FR-002, FR-003, SC-002): a configured Claude provider reaches the Claude Code launch
//! only, as its provider variables; Foundry's key content is in the environment of that one
//! process and nowhere else; a missing or empty provider file refuses the start, naming key and
//! path only.
//!
//! Unix only, like `ai_cli_config.rs` (a `#!/bin/sh` stand-in for `claude`); a separate target
//! because it sets `PATH`.
// unix-only: the stand-in is a `#!/bin/sh` script, made executable with `PermissionsExt`.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::project::{Availability, Project};
use micold_core::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode,
};
use micold_core::settings::{JsonFileSettingsStore, Settings, SettingsStore};
use micold_core::store::{JsonFileStore, ProjectStore};
use micold_core::terminal::LaunchMode;
use micold_core::workspace::Workspace;
use micold_daemon::catalog::Catalog;
use micold_daemon::config_load::LoadedFile;
use micold_daemon::config_watch::ConfigRuntime;
use micold_daemon::state::DaemonState;
use uuid::Uuid;

const SECRET: &str = "foundry-secret-value-1952";

/// `PATH` is process-global; the tests of this binary take turns.
static PATH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A `claude` stand-in that records its environment, then reads stdin until closed.
fn stand_in(bin: &Path) {
    for name in ["claude", "codex"] {
        let env_file = bin.join(format!("{name}.env"));
        let script = format!(
            "#!/bin/sh\nenv > '{e}.tmp'\nmv '{e}.tmp' '{e}'\nexec cat > /dev/null\n",
            e = env_file.display(),
        );
        let path = bin.join(name);
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Everything the daemon logs while these tests run (one global subscriber for the binary).
#[derive(Clone, Default)]
struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

fn logs() -> String {
    static LOGS: std::sync::OnceLock<Captured> = std::sync::OnceLock::new();
    let captured = LOGS.get_or_init(|| {
        let captured = Captured::default();
        tracing::subscriber::set_global_default(
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::TRACE)
                .with_ansi(false)
                .with_writer(captured.clone())
                .finish(),
        )
        .unwrap();
        captured
    });
    String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned()
}

fn wait_for(file: &Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if file.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    file.exists()
}

/// A state holding one Claude Code session, configured with `entry` (the `[[ai.cli]]` body).
fn state_with(project: &Path, store: &Path, entry: &str) -> (DaemonState, SessionId) {
    state_with_cli(project, store, entry, AiCli::ClaudeCode)
}

/// As [`state_with`], for a session of `cli`.
fn state_with_cli(
    project: &Path,
    store: &Path,
    entry: &str,
    cli: AiCli,
) -> (DaemonState, SessionId) {
    let id = SessionId::from_uuid(Uuid::from_u128(0x1952));
    let session = Session::restored(
        id,
        SessionLocation::Default,
        SessionLabel::Named("AI".into()),
        TerminalMode::AiCli,
        cli,
    );
    let mut sessions = BTreeMap::new();
    sessions.insert(project.to_path_buf(), vec![session]);
    let workspace = Workspace {
        projects: vec![Project::new(
            project.to_path_buf(),
            false,
            Availability::Available,
        )],
        active: Some(project.to_path_buf()),
        sessions,
        ..Default::default()
    };
    let projects_path = store.join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    JsonFileSettingsStore::at(store.join("settings.json"))
        .save(&Settings {
            env_include_enabled: false,
            ..Settings::default()
        })
        .unwrap();
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    );
    let state = DaemonState::new(catalog);
    let text = format!(
        "schema = 1\n[daemon]\nname = \"d\"\nkind = \"host\"\n\n[[ai.cli]]\nid = \"claude_code\"\n{entry}"
    );
    let config = micold_core::daemon_config::parse(&text, "test.toml").expect("a valid config");
    state.set_config(Arc::new(ConfigRuntime::new(LoadedFile {
        path: PathBuf::from("test.toml"),
        config,
        hash: "x".to_string(),
        warnings: Vec::new(),
    })));
    (state, id)
}

fn with_stand_in_on_path<T>(test: impl FnOnce(&Path) -> T) -> T {
    let _guard = PATH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let bin = tempfile::tempdir().unwrap();
    stand_in(bin.path());
    let previous = std::env::var_os("PATH");
    std::env::set_var(
        "PATH",
        std::env::join_paths([
            bin.path().to_path_buf(),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
        ])
        .unwrap(),
    );
    let out = test(bin.path());
    match previous {
        Some(p) => std::env::set_var("PATH", p),
        None => std::env::remove_var("PATH"),
    }
    out
}

/// The environment Claude Code recorded when started with `entry`.
fn launch_env(entry: &str, file: &Path) -> String {
    launch_env_of(entry, file, AiCli::ClaudeCode, "claude")
}

/// As [`launch_env`], for a session of `cli` whose stand-in is `bin_name`.
fn launch_env_of(entry: &str, file: &Path, cli: AiCli, bin_name: &str) -> String {
    logs();
    with_stand_in_on_path(|bin| {
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let entry = entry.replace("FILE", &file.display().to_string());
        let (state, id) = state_with_cli(project.path(), store.path(), &entry, cli);
        state
            .start_session(id, LaunchMode::Fresh)
            .expect("start the session");
        let live = state.live_session(id).expect("registered");
        assert!(
            wait_for(&bin.join(format!("{bin_name}.env"))),
            "the stand-in must run"
        );
        live.kill().expect("kill");
        std::fs::read_to_string(bin.join(format!("{bin_name}.env"))).unwrap()
    })
}

#[test]
fn bedrock_and_vertex_pass_their_variables_with_the_file_path_only() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cred");
    std::fs::write(&file, SECRET).unwrap();
    let path = file.display();
    for (provider, vars) in [
        (
            "bedrock",
            vec![
                "CLAUDE_CODE_USE_BEDROCK=1".to_string(),
                format!("AWS_SHARED_CREDENTIALS_FILE={path}"),
            ],
        ),
        (
            "vertex",
            vec![
                "CLAUDE_CODE_USE_VERTEX=1".to_string(),
                format!("GOOGLE_APPLICATION_CREDENTIALS={path}"),
            ],
        ),
    ] {
        let env = launch_env(
            &format!("provider = \"{provider}\"\nprovider_file = \"FILE\"\n"),
            &file,
        );
        for var in &vars {
            assert!(env.lines().any(|l| l == var), "{provider}: {var} in {env}");
        }
        assert!(!env.contains(SECRET), "{provider}: content leaked: {env}");
    }
}

#[test]
fn foundry_passes_the_trimmed_key_to_the_claude_launch() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("key");
    std::fs::write(&file, format!("  {SECRET}\n")).unwrap();
    let env = launch_env("provider = \"foundry\"\nprovider_file = \"FILE\"\n", &file);
    assert!(
        env.lines().any(|l| l == "CLAUDE_CODE_USE_FOUNDRY=1"),
        "{env}"
    );
    assert!(
        env.lines()
            .any(|l| l == format!("ANTHROPIC_FOUNDRY_API_KEY={SECRET}")),
        "{env}"
    );
    assert!(!logs().contains(SECRET), "the key content reached the logs");
}

#[test]
fn another_cli_launch_gets_no_claude_provider_variables() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("key");
    std::fs::write(&file, SECRET).unwrap();
    let env = launch_env_of(
        "provider = \"foundry\"\nprovider_file = \"FILE\"\n",
        &file,
        AiCli::Codex,
        "codex",
    );
    for name in [
        "CLAUDE_CODE_USE_FOUNDRY",
        "ANTHROPIC_FOUNDRY_API_KEY",
        "CLAUDE_CODE_USE_BEDROCK",
    ] {
        assert!(!env.lines().any(|l| l.starts_with(name)), "{name}: {env}");
    }
    assert!(!env.contains(SECRET), "{env}");
}

#[test]
fn no_provider_variables_without_a_provider() {
    let dir = tempfile::tempdir().unwrap();
    let env = launch_env("", &dir.path().join("none"));
    for name in [
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
        "ANTHROPIC_FOUNDRY_API_KEY",
    ] {
        assert!(!env.lines().any(|l| l.starts_with(name)), "{name}: {env}");
    }
}

#[test]
fn a_missing_or_empty_provider_file_refuses_the_start_without_the_content() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty");
    std::fs::write(&empty, "\n").unwrap();
    let missing = dir.path().join("missing");
    // A directory in place of the file: unreadable even for root, which ignores mode bits.
    let unreadable = dir.path().join("unreadable");
    std::fs::create_dir(&unreadable).unwrap();
    for (file, state) in [
        (empty, "empty"),
        (missing, "missing"),
        (unreadable, "unreadable"),
    ] {
        let message = with_stand_in_on_path(|bin| {
            let project = tempfile::tempdir().unwrap();
            let store = tempfile::tempdir().unwrap();
            let entry = format!(
                "provider = \"foundry\"\nprovider_file = \"{}\"\n",
                file.display()
            );
            let (daemon, id) = state_with(project.path(), store.path(), &entry);
            let err = daemon
                .start_session(id, LaunchMode::Fresh)
                .expect_err("a bad provider file must refuse the start");
            assert!(!bin.join("claude.env").exists(), "must not launch");
            err.to_string()
        });
        assert!(message.contains(state), "{message}");
        assert!(message.contains(&file.display().to_string()), "{message}");
        assert!(message.contains("provider_file"), "{message}");
        assert!(!message.contains(SECRET), "{message}");
    }
    assert!(!logs().contains(SECRET), "the key content reached the logs");
}
