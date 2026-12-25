//! The service answers "which AI CLIs are there?" about **itself** (feature 027, FR-023c).
//!
//! This is a one-message RPC, and the interesting part is not the message — it is *which process
//! runs the `PATH` walk*. Before 027 the client walked its own, which under sandboxed placement
//! describes the host while the sessions run in a container. The answer was plausible and wrong,
//! which is the worst combination and the reason FR-023c exists.
//!
//! So the assertions here are about the answer tracking **this process's** environment, not about
//! the wire shape: install a stub on `PATH` and the reply grows a CLI; hide every CLI and the
//! reply is empty. A test that only checked "a reply arrives" would have passed against the old,
//! wrong arrangement too.
//!
//! The client half of the same claim is
//! `micold-client/tests/cli_availability_comes_from_the_service.rs`, which asserts the client
//! *cannot* answer it locally any more.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::platform::settings::{JsonFileSettingsStore, Settings, SettingsStore};
use micold_core::sessions::cli_reason::SpawnEnv;
use micold_core::sessions::session::AiCli;
use micold_core::workspaces::depth::{Depth, Standing};
use micold_core::workspaces::fs_scan::StdFolderScanner;
use micold_core::workspaces::store::JsonFileStore;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

#[path = "support/conn.rs"]
mod conn;
use conn::{connect, Client};

/// `PATH` is process-global, and every test here moves it.
fn env_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Ask which CLIs a session in `cwd` would find (`None`: no directory is in play, as in Settings).
async fn ask(client: &mut Client, req: u64, cwd: Option<&Path>) -> Vec<AiCli> {
    ask_env(client, req, cwd).await.0
}

/// [`ask`], with the state of the environment the answer was read from (feature 037, contract A2).
async fn ask_env(
    client: &mut Client,
    req: u64,
    cwd: Option<&Path>,
) -> (Vec<AiCli>, Option<SpawnEnv>) {
    client
        .send(Frame::Control(ClientMsg::AiCliAvailabilityRequest {
            req,
            cwd: cwd.map(Path::to_path_buf),
        }))
        .await
        .unwrap();
    loop {
        match client.next().await.unwrap().unwrap() {
            Frame::Control(DaemonMsg::AiCliAvailability {
                req: got,
                available,
                env,
            }) => {
                assert_eq!(
                    got, req,
                    "the reply must carry the request's correlation id"
                );
                return (available, env);
            }
            Frame::Control(DaemonMsg::CatalogChanged { .. }) => continue,
            Frame::Grid(_) | Frame::Routed(_) => continue,
            other => panic!("expected AiCliAvailability, got {other:?}"),
        }
    }
}

/// A `PATH` holding exactly the stubs named, and nothing else that is an AI CLI.
///
/// Both directions in one guard, because the two tests are the same claim read forwards and
/// backwards: the answer is *this process's* environment, so putting a CLI there must add it and
/// taking every CLI away must empty it.
struct ScratchPath {
    previous: Option<std::ffi::OsString>,
    _dir: tempfile::TempDir,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl ScratchPath {
    fn with(commands: &[&str]) -> Self {
        let guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var_os("PATH");
        let dir = tempfile::tempdir().unwrap();
        for command in commands {
            let path = dir.path().join(command);
            std::fs::write(&path, b"#!/bin/sh\n").unwrap();
        }
        // The scratch directory *replaces* `PATH` rather than prefixing it: a developer machine
        // with `claude` installed would otherwise make the "nothing available" case pass for the
        // wrong reason, or rather fail to be the case at all.
        std::env::set_var("PATH", dir.path());
        Self {
            previous,
            _dir: dir,
            _guard: guard,
        }
    }
}

impl Drop for ScratchPath {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var("PATH", value),
            None => std::env::remove_var("PATH"),
        }
    }
}

#[tokio::test]
async fn the_service_reports_the_clis_on_its_own_path() {
    let claude = AiCli::ClaudeCode.provider().command();
    let _path = ScratchPath::with(&[claude]);

    // Environment-include off, so the service's own `PATH` is what a session gets: the default
    // would source the developer's `~/.bashrc`, and what that adds is not this test's subject.
    let store = tempfile::tempdir().unwrap();
    let state = service_with(store.path(), None);
    let mut client = connect(&state).await;

    assert_eq!(
        ask(&mut client, 7, None).await,
        vec![AiCli::ClaudeCode],
        "the service reported something other than what is on its own PATH — which is the whole \
         content of FR-023c, since under sandboxed placement its PATH is the image's and the \
         client's is the host's"
    );
}

/// Empty is an answer, not a failure.
///
/// A substituted image that ships no AI CLI is FR-023b's whole scenario, and it has to reach the
/// user as "this image provides none" rather than as a missing reply the client renders as
/// "not asked yet".
#[tokio::test]
async fn an_environment_with_no_cli_reports_an_empty_set_rather_than_failing() {
    let _path = ScratchPath::with(&[]);

    // Environment-include off, so the service's own `PATH` is what a session gets: the default
    // would source the developer's `~/.bashrc`, and what that adds is not this test's subject.
    let store = tempfile::tempdir().unwrap();
    let state = service_with(store.path(), None);
    let mut client = connect(&state).await;

    assert!(
        ask(&mut client, 1, None).await.is_empty(),
        "an environment with no AI CLI must answer with an empty set, not with silence"
    );
}

/// #1532, contract row `enabled`: `enabled = false` hides a CLI regardless of `PATH` — the
/// configuration overrules installation, on every daemon kind.
#[tokio::test]
async fn a_cli_disabled_in_the_configuration_is_hidden_even_though_it_is_on_path() {
    let claude = AiCli::ClaudeCode.provider().command();
    let _path = ScratchPath::with(&[claude]);

    let store = tempfile::tempdir().unwrap();
    let state = service_with(store.path(), None);
    let text = "schema = 1\n[daemon]\nname = \"d\"\nkind = \"kubernetes\"\n\n[[ai.cli]]\nid = \"claude_code\"\nenabled = false\n";
    let config =
        micold_core::platform::daemon_config::parse(text, "test.toml").expect("a valid config");
    state.set_config(Arc::new(
        micold_daemon::platform::config_watch::ConfigRuntime::new(
            micold_daemon::platform::config_load::LoadedFile {
                path: PathBuf::from("test.toml"),
                config,
                hash: "x".to_string(),
                warnings: Vec::new(),
            },
        ),
    ));
    let mut client = connect(&state).await;

    assert!(
        ask(&mut client, 1, None).await.is_empty(),
        "claude_code is on PATH but `enabled = false` must hide it from availability"
    );
}

// ---------------------------------------------------------------------------------------
// BUG-001 (feature 029, FR-003b): the answer follows the environment a session is spawned with
// ---------------------------------------------------------------------------------------

/// The service's own `PATH` with every directory that holds an AI CLI taken out, and `front`
/// (when given) put ahead of what is left.
///
/// Narrowed rather than replaced, unlike [`ScratchPath`]: the environment-include script is
/// sourced by a real `bash` (PowerShell on Windows) that the service finds on this `PATH`, so it
/// has to stay usable. Taking out only the CLI directories is enough to make a developer machine
/// with `claude` or `pi` installed look like one without them.
struct ServicePath {
    previous: Option<std::ffi::OsString>,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl ServicePath {
    fn without_clis(front: Option<&Path>) -> Self {
        let guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var_os("PATH");
        let commands: Vec<&str> = AiCli::ALL
            .iter()
            .map(|cli| cli.provider().command())
            .collect();
        let kept = previous
            .iter()
            .flat_map(std::env::split_paths)
            .filter(|dir| !commands.iter().any(|command| holds_command(dir, command)));
        let joined =
            std::env::join_paths(front.map(Path::to_path_buf).into_iter().chain(kept)).unwrap();
        std::env::set_var("PATH", joined);
        Self {
            previous,
            _guard: guard,
        }
    }
}

impl Drop for ServicePath {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var("PATH", value),
            None => std::env::remove_var("PATH"),
        }
    }
}

/// Whether `dir` holds `command`, under its bare name or any `PATHEXT` extension (Windows).
fn holds_command(dir: &Path, command: &str) -> bool {
    let extensions = std::env::var("PATHEXT").unwrap_or_default();
    std::iter::once(String::new())
        .chain(
            extensions
                .split(';')
                .filter(|ext| !ext.is_empty())
                .map(str::to_string),
        )
        .any(|ext| dir.join(format!("{command}{ext}")).is_file())
}

/// A directory holding `command`. Presence is what availability checks, so an empty file is an
/// installed CLI here.
fn bin_with(command: &str) -> tempfile::TempDir {
    let bin = tempfile::tempdir().unwrap();
    std::fs::write(bin.path().join(command), b"#!/bin/sh\n").unwrap();
    bin
}

/// An environment-include script in `dir`, sourced by `bash`.
fn include_script(dir: &Path, body: &str) -> PathBuf {
    let script = dir.join("env-include.sh");
    std::fs::write(&script, body).unwrap();
    script
}

/// The line that puts `bin` in front of `PATH`.
fn prepend_to_path(bin: &Path) -> String {
    format!("export PATH=\"{}:$PATH\"\n", bin.display())
}

/// A service whose settings turn environment-include on (with `script`) or off.
fn service_with(store: &Path, env_include: Option<&Path>) -> Arc<DaemonState> {
    service_with_script(store, env_include, env_include.is_some())
}

/// A service with `script` configured and environment-include `enabled` or not — off with a script
/// in place is the reporter's own configuration (BUG-001).
fn service_with_script(store: &Path, script: Option<&Path>, enabled: bool) -> Arc<DaemonState> {
    service_with_settings(
        store,
        &Settings {
            env_include_enabled: enabled,
            env_include_script_path: script
                .map(|script| script.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..Settings::default()
        },
    )
}

/// A service started with exactly these settings.
fn service_with_settings(store: &Path, settings: &Settings) -> Arc<DaemonState> {
    JsonFileSettingsStore::at(store.join("settings.json"))
        .save(settings)
        .unwrap();
    Arc::new(DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(store.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    )))
}

/// A1: a CLI that only the environment-include script puts on `PATH` for a directory is offered
/// for that directory — the reported defect, through the real protocol and a real script.
///
/// `pi` installed with `npm install -g` under mise or nvm is exactly this: a login-started
/// service's own `PATH` lacks the version manager's directory, the sessions it spawns have it.
#[tokio::test]
async fn a_cli_on_the_path_env_include_adds_for_a_directory_is_offered_for_it() {
    let session_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let unix = prepend_to_path(session_bin.path());
    let script = include_script(store.path(), &unix);

    let state = service_with(store.path(), Some(&script));
    let mut client = connect(&state).await;

    assert_eq!(
        ask(&mut client, 3, Some(project.path())).await,
        vec![AiCli::Pi],
        "a CLI a session started in this directory would find must be offered for it, even \
         though the session service's own PATH does not hold it (FR-003b, SC-001a)"
    );
}

/// U4: the service's answer for a directory walks the `PATH` from that directory's
/// environment-include result, when environment-include is on.
#[test]
fn the_answer_for_a_directory_walks_the_path_env_include_resolves_there() {
    let session_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let unix = prepend_to_path(session_bin.path());
    let script = include_script(store.path(), &unix);

    let state = service_with(store.path(), Some(&script));

    assert_eq!(
        state.ai_clis_available_in(project.path()),
        vec![AiCli::Pi],
        "the PATH that decides is the one a session spawned in this directory gets, and \
         environment-include is what gives it one (FR-003b)"
    );
}

/// U5: with environment-include off, a session gets the service's own `PATH`, so that is the one
/// the answer walks.
#[test]
fn with_env_include_off_the_answer_walks_the_services_own_path() {
    let service_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(Some(service_bin.path()));
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();

    let state = service_with(store.path(), None);

    assert_eq!(
        state.ai_clis_available_in(project.path()),
        vec![AiCli::Pi],
        "with environment-include off a session inherits the service's own PATH, so a CLI there \
         is one a session would find (FR-003, FR-003b)"
    );
}

/// U6: environment-include on, but the script leaves `PATH` alone — the resolved environment then
/// carries no `PATH`, and a session inherits the service's own. So that is the one walked, not an
/// empty one.
#[test]
fn a_script_that_leaves_path_alone_answers_from_the_services_own_path() {
    let service_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(Some(service_bin.path()));
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let script = include_script(store.path(), "export BUG001_UNRELATED=1\n");

    let state = service_with(store.path(), Some(&script));

    assert_eq!(
        state.ai_clis_available_in(project.path()),
        vec![AiCli::Pi],
        "a script that does not touch PATH leaves a session with the service's own PATH, so a \
         CLI there is still one a session would find (FR-003b)"
    );
}

/// U7: a second answer for the same directory comes from the cache spawns already share — the
/// script runs once, not once per question (SC-006a as amended).
#[test]
fn a_second_answer_for_a_directory_does_not_run_the_script_again() {
    let session_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let runs = store.path().join("runs");
    let unix = prepend_to_path(session_bin.path());
    let script = include_script(
        store.path(),
        &format!("echo run >> '{}'\n{unix}", runs.display()),
    );

    let state = service_with(store.path(), Some(&script));
    let first = state.availability_in(project.path());
    let second = state.availability_in(project.path());

    assert_eq!(
        first,
        (vec![AiCli::Pi], SpawnEnv::Applied),
        "fixture check: the script ran and put the CLI on the PATH"
    );
    assert_eq!(
        first, second,
        "the same directory gives the same answer and the same state: the state is kept from the \
         one attempt, not found out by another (037 FR-014)"
    );
    assert_eq!(
        std::fs::read_to_string(&runs).unwrap().lines().count(),
        1,
        "the environment for a directory is resolved once and then served from the cache that \
         spawns there use too; asking again, or reading the state, must not run the script again \
         (SC-006a, 037 SC-006)"
    );
}

/// U9: a request that names no directory — Settings, where none is in play — is answered for the
/// user's home directory: the script is sourced there.
#[tokio::test]
async fn a_request_with_no_directory_is_answered_for_the_home_directory() {
    let _service = ServicePath::without_clis(None);
    let store = tempfile::tempdir().unwrap();
    let seen = store.path().join("sourced-in");
    let script = include_script(store.path(), &format!("pwd > '{}'\n", seen.display()));
    let home = directories::UserDirs::new()
        .expect("fixture check: this machine has a home directory")
        .home_dir()
        .to_path_buf();

    let state = service_with(store.path(), Some(&script));
    let mut client = connect(&state).await;
    ask(&mut client, 9, None).await;

    let sourced_in = std::fs::read_to_string(&seen).unwrap_or_default();
    assert_eq!(
        std::fs::canonicalize(sourced_in.trim()).ok(),
        std::fs::canonicalize(&home).ok(),
        "with no directory named, the environment that decides is the one a session in the home \
         directory would get (FR-003b); the script ran in {sourced_in:?}"
    );
}

/// U10: resolving the environment can take up to the environment-include timeout, and the
/// connection loop is also where this client's `Ping` is answered — so a slow script must not
/// hold up the next request on the same connection (FR-003b's last sentence).
#[tokio::test]
async fn a_slow_environment_does_not_hold_up_the_next_request_on_the_connection() {
    const SLOW_SECONDS: u32 = 3;
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let script = include_script(store.path(), &format!("sleep {SLOW_SECONDS}\n"));

    let state = service_with(store.path(), Some(&script));
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(ClientMsg::AiCliAvailabilityRequest {
            req: 10,
            cwd: Some(project.path().to_path_buf()),
        }))
        .await
        .unwrap();
    client
        .send(Frame::Control(ClientMsg::LogLocationRequest { req: 11 }))
        .await
        .unwrap();

    loop {
        match client.next().await.unwrap().unwrap() {
            Frame::Control(DaemonMsg::LogLocation { req, .. }) => {
                assert_eq!(req, 11, "fixture check: the reply to the second request");
                break;
            }
            Frame::Control(DaemonMsg::AiCliAvailability { .. }) => panic!(
                "the availability answer arrived before the request sent after it: resolving the \
                 environment held up the connection loop for the script's {SLOW_SECONDS}s"
            ),
            Frame::Control(DaemonMsg::CatalogChanged { .. })
            | Frame::Grid(_)
            | Frame::Routed(_) => continue,
            other => panic!("expected LogLocation, got {other:?}"),
        }
    }
}

/// A3: with environment-include off, a CLI that only the script would add is not offered — a
/// session spawned there would not get the script's `PATH` either, so it would not find the CLI.
#[tokio::test]
async fn with_env_include_off_a_cli_only_the_script_would_add_is_not_offered() {
    let session_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let unix = prepend_to_path(session_bin.path());
    let script = include_script(store.path(), &unix);

    let state = service_with_script(store.path(), Some(&script), false);
    let mut client = connect(&state).await;

    let offered = ask(&mut client, 4, Some(project.path())).await;
    assert!(
        offered.is_empty(),
        "environment-include is off, so a session here gets the service's own PATH, which holds \
         no CLI; offering one would start a session that cannot find it (FR-003, FR-003b), got \
         {offered:?}"
    );
}

// --- Feature 037, contract A2: the answer carries the state of the environment it was read from ---

/// S1 (U28): environment-include off. The script is in place and would add the CLI, which is the
/// reporter's own setup.
#[tokio::test]
async fn with_env_include_off_the_answer_says_it_is_off() {
    let session_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let unix = prepend_to_path(session_bin.path());
    let script = include_script(store.path(), &unix);

    let state = service_with_script(store.path(), Some(&script), false);
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 21, Some(project.path())).await,
        (Vec::new(), Some(SpawnEnv::IncludeOff)),
        "with environment-include off a session gets only the service's own PATH, and the answer \
         must say that is why (FR-001 row 1)"
    );
}

/// S2 (U29): on, and the script path is blank.
#[tokio::test]
async fn with_a_blank_script_path_the_answer_says_no_script_is_sourced() {
    let service_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(Some(service_bin.path()));
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();

    let state = service_with_settings(
        store.path(),
        &Settings {
            env_include_enabled: true,
            env_include_script_path: "   ".into(),
            ..Settings::default()
        },
    );
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 22, Some(project.path())).await,
        (vec![AiCli::Pi], Some(SpawnEnv::NoScriptPath)),
        "on with no script path sources nothing: the answer walks the service's own PATH and \
         says so (FR-001 row 2)"
    );
}

/// S3 (U30): on, and nothing exists at the script path.
#[tokio::test]
async fn a_script_path_that_names_no_file_is_reported_as_not_found() {
    let service_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(Some(service_bin.path()));
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();

    let state = service_with(store.path(), Some(&store.path().join("no-such-script")));
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 23, Some(project.path())).await,
        (vec![AiCli::Pi], Some(SpawnEnv::ScriptNotFound)),
        "nothing at the script path: the service's own PATH is walked and the answer says the \
         script was not found (FR-001 row 3)"
    );
}

/// S4 (U31): on, and the script exits with an error.
#[tokio::test]
async fn a_script_that_exits_with_an_error_is_reported_as_failed() {
    let service_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(Some(service_bin.path()));
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let script = include_script(store.path(), "exit 3\n");

    let state = service_with(store.path(), Some(&script));
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 24, Some(project.path())).await,
        (vec![AiCli::Pi], Some(SpawnEnv::ScriptFailed)),
        "a script that exits 3 adds nothing: the service's own PATH is walked and the answer says \
         the script failed (FR-001 row 4)"
    );
}

/// S4 (U32): a script path that exists and cannot be sourced is attempted and fails. It is not
/// "not found" (FR-001's note, decision D14).
#[cfg(unix)]
#[tokio::test]
async fn a_script_path_that_names_a_directory_is_reported_as_failed_not_as_not_found() {
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let not_a_script = tempfile::tempdir().unwrap();

    let state = service_with(store.path(), Some(not_a_script.path()));
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 25, Some(project.path())).await,
        (Vec::new(), Some(SpawnEnv::ScriptFailed)),
        "a directory at the script path exists, so the attempt is made and fails: the state is \
         the one the environment-include group shows for it (FR-001)"
    );
}

/// S5 (U33): on, and the script runs past the timeout.
#[tokio::test]
async fn a_script_that_runs_past_the_timeout_is_reported_as_timed_out() {
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let script = include_script(store.path(), "sleep 5\n");

    let state = service_with_settings(
        store.path(),
        &Settings {
            env_include_enabled: true,
            env_include_script_path: script.to_string_lossy().into_owned(),
            env_include_timeout_secs: 1,
            ..Settings::default()
        },
    );
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 26, Some(project.path())).await,
        (Vec::new(), Some(SpawnEnv::ScriptTimedOut)),
        "a script that sleeps past the 1 s timeout applies nothing, and the answer says it timed \
         out (FR-001 row 5)"
    );
}

/// S6 (U34): on, the script succeeded and added the CLI's directory.
#[tokio::test]
async fn a_script_that_adds_the_cli_is_reported_as_applied_and_the_cli_is_offered() {
    let session_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let unix = prepend_to_path(session_bin.path());
    let script = include_script(store.path(), &unix);

    let state = service_with(store.path(), Some(&script));
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 27, Some(project.path())).await,
        (vec![AiCli::Pi], Some(SpawnEnv::Applied)),
        "the script ran and its PATH additions reached the session (FR-001 row 6)"
    );
}

/// S6 (U35): the other side of U34. The script succeeded and changed nothing, so "applied" is the
/// true state and the CLI is still not there: the one state in which "not found" is the reason.
#[tokio::test]
async fn a_script_that_succeeds_and_adds_nothing_is_still_reported_as_applied() {
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let script = include_script(store.path(), "export F037_UNRELATED=1\n");

    let state = service_with(store.path(), Some(&script));
    let mut client = connect(&state).await;

    assert_eq!(
        ask_env(&mut client, 28, Some(project.path())).await,
        (Vec::new(), Some(SpawnEnv::Applied)),
        "a script that succeeds and leaves the PATH alone was applied; the CLI is missing from \
         the PATH sessions get, script included (Edge Cases)"
    );
}

/// S7 (U36): no directory can be resolved. No attempt is made, so the state is known only where
/// the settings alone decide it.
#[test]
fn with_no_directory_the_state_is_known_only_from_the_settings() {
    let service_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(Some(service_bin.path()));
    let script_dir = tempfile::tempdir().unwrap();
    let unix = prepend_to_path(script_dir.path());
    let script = include_script(script_dir.path(), &unix);

    let off = tempfile::tempdir().unwrap();
    assert_eq!(
        service_with_script(off.path(), Some(&script), false).availability_for(None),
        (vec![AiCli::Pi], Some(SpawnEnv::IncludeOff)),
        "off holds for every directory, so it is known with none"
    );
    let blank = tempfile::tempdir().unwrap();
    assert_eq!(
        service_with_script(blank.path(), None, true).availability_for(None),
        (vec![AiCli::Pi], Some(SpawnEnv::NoScriptPath)),
        "a blank script path holds for every directory, so it is known with none"
    );
    let on = tempfile::tempdir().unwrap();
    assert_eq!(
        service_with(on.path(), Some(&script)).availability_for(None),
        (vec![AiCli::Pi], None),
        "the settings call for an attempt and there is no directory to make it in: the state is \
         not known, and no reason may be given (FR-011)"
    );
}

/// Contract A3 (U39): saving the environment-include settings changes the next answer for the same
/// directory, with no restart of the service (FR-013).
#[test]
fn turning_env_include_on_changes_the_next_answer_for_the_same_directory() {
    let session_bin = bin_with(AiCli::Pi.provider().command());
    let _service = ServicePath::without_clis(None);
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let unix = prepend_to_path(session_bin.path());
    let script = include_script(store.path(), &unix);

    let state = service_with_script(store.path(), Some(&script), false);
    assert_eq!(
        state.availability_in(project.path()),
        (Vec::new(), SpawnEnv::IncludeOff),
        "fixture check: off, and the CLI is not offered"
    );

    state.set_env_include(Some(true), None, None).unwrap();

    assert_eq!(
        state.availability_in(project.path()),
        (vec![AiCli::Pi], SpawnEnv::Applied),
        "the same service, the same directory: the answer after the save carries the new state \
         and the CLI the script adds (FR-013, SC-002)"
    );
}

fn catalog_at(dir: &std::path::Path) -> Catalog {
    Catalog::load(
        Box::new(JsonFileStore::at(dir.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(dir.join("settings.json"))),
    )
}

#[test]
fn a_session_started_on_the_third_cli_records_it_and_keeps_it_across_a_restart() {
    // Feature 029, T016 (FR-008, SC-002): what a session carries is its own, and it is what a resume
    // reads: the record taken at creation is found again by a daemon that booted afresh.
    //
    // Pi rather than Copilot on purpose. A provider added after the persisted form was fixed is
    // where a serde round-trip would break quietly — the session would come back on whatever
    // `AiCli::default()` is, which is a different CLI's conversation store, and the row would look
    // plausible while resuming nothing.
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    let mut catalog = catalog_at(dir.path());

    // Sessions are persisted per *known* project, so an unregistered path would round-trip
    // nothing and fail below for a reason that has nothing to do with the CLI.
    std::fs::create_dir_all(&project).unwrap();
    catalog.add_project(&project, &StdFolderScanner).unwrap();

    let id = catalog
        .create_session(
            &project,
            "",
            AiCli::Pi,
            Some(false),
            micold_core::sessions::occupancy::Additional::No,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    assert_eq!(
        catalog
            .sessions_for(&project)
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.provider),
        Some(AiCli::Pi),
        "the session records the CLI it was started on"
    );

    // A whole new daemon over the same files — the only test of persistence that means anything.
    drop(catalog);
    let restarted = catalog_at(dir.path());
    assert_eq!(
        restarted
            .sessions_for(&project)
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.provider),
        Some(AiCli::Pi),
        "and still records it after a restart, so a resume reaches Pi's own store"
    );
}
