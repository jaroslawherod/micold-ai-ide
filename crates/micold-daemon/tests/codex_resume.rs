//! Feature 488, M3 and M4 (US3, T020, T025): a restarted Codex or OpenCode session resumes its own
//! conversation, and only its own.
//!
//! A stand-in `codex` on `PATH` writes a rollout file in Codex's store layout, and a stand-in
//! `opencode` answers `session list` for the conversations it recorded; both record their
//! arguments. The daemon binds the conversation after the spawn.

// unix-only: the stand-in CLI is a `#!/bin/sh` script.
#![cfg(unix)]

#[path = "support/env.rs"]
mod env_support;
#[path = "support/mcp.rs"]
mod mcp_support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use env_support::Env;
use mcp_support::*;
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{AiCli, SessionLabel, TerminalMode};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

/// The tests change process-wide variables (`PATH`, `HOME`, …); one at a time.
static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A `codex` that logs its arguments and, when not resuming, records a conversation for its
/// working directory the way Codex does: `sessions/Y/M/D/rollout-<ts>-<id>.jsonl`.
fn install_codex(bin: &Path, home: &Path) {
    let script = format!(
        r#"#!/bin/sh
[ "$1" = --help ] && exit 0
echo "$@" >> '{bin}/args.log'
record() {{
  id=$(printf '%08d-0000-4000-8000-%012d' "$1" $$)
  dir='{home}/sessions/2026/10/09'
  mkdir -p "$dir"
  file="$dir/rollout-2026-10-09T10-00-00-$id.jsonl"
  printf '{{"type":"session_meta","payload":{{"id":"%s","cwd":"%s"}}}}\n' "$id" "$(pwd -P)" > "$file"
  printf '{{"type":"event_msg","payload":{{"type":"user_message","message":"hello codex"}}}}\n' >> "$file"
}}
if [ "$1" != resume ]; then
  # A test that needs every session running before any conversation exists holds this (#2761).
  while [ -z "$OUTSIDE" ] && [ -e '{bin}/hold' ]; do sleep 0.05; done
  record 1
  # The real CLI keeps the rollout of its conversation open.
  exec 8>>"$file"
  # `again`: the user starts a new conversation inside the running CLI (`/new`).
  while [ ! -e '{bin}/again' ]; do sleep 0.05; done
  record 2
  exec 9>>"$file"
fi
exec sleep 600
"#,
        bin = bin.display(),
        home = home.display()
    );
    let path = bin.join("codex");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// An `opencode` that logs the arguments of a launch and, when not resuming, records a
/// conversation for its working directory that `session list` then reports, the way OpenCode's
/// CLI does. Its creation time is far in the future, so it is always "after the spawn".
fn install_opencode(bin: &Path) {
    let script = format!(
        r#"#!/bin/sh
store='{bin}/recorded'
mkdir -p "$store"
if [ "$1" = session ]; then
  printf '['
  sep=''
  for f in "$store"/*.json; do
    [ -f "$f" ] || continue
    printf '%s' "$sep"; cat "$f"; sep=','
  done
  printf ']'
  exit 0
fi
if [ "$1" = export ]; then
  printf '{{"messages":[{{"info":{{"role":"user"}},"parts":[{{"type":"text","text":"hello opencode"}}]}}]}}'
  exit 0
fi
echo "$@" >> '{bin}/args.log'
record() {{
  printf '{{"id":"%s","title":"t","created":4102444800000,"updated":4102444800000,"directory":"%s"}}' "$1" "$(pwd -P)" > "$store/$1.json"
  # What Micold's plugin does on the CLI's own `session.created`: the first one only.
  if [ -n "$MICOLD_BIND_FILE" ] && [ ! -e "$MICOLD_BIND_FILE" ]; then
    printf '%s' "$1" > "$MICOLD_BIND_FILE"
  fi
}}
if [ "$1" != --session ]; then
  # The conversation appears a moment after the start, as with the real CLI. A test that needs
  # every session running before any conversation exists holds this (#2761).
  sleep 1
  while [ -z "$OUTSIDE" ] && [ -e '{bin}/hold' ]; do sleep 0.05; done
  record "ses_$$"
  # `again`: the user starts a new conversation inside the running CLI (`/new`).
  while [ ! -e '{bin}/again' ]; do sleep 0.05; done
  record "ses_again_$$"
fi
exec sleep 600
"#,
        bin = bin.display()
    );
    let path = bin.join("opencode");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

struct Fixture {
    cli: AiCli,
    _env: Env,
    bin: PathBuf,
    config_dir: PathBuf,
    project: PathBuf,
    store: PathBuf,
    state: Arc<DaemonState>,
    _dirs: Vec<tempfile::TempDir>,
}

fn open_state(store: &Path) -> Arc<DaemonState> {
    Arc::new(DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(store.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    )))
}

impl Fixture {
    /// A project with worktree `b` holding one Codex session per id in `ids`.
    async fn new(cli: AiCli, ids: &[u128]) -> Self {
        Self::with_modes(
            cli,
            &ids.iter()
                .map(|n| (*n, TerminalMode::AiCli))
                .collect::<Vec<_>>(),
        )
        .await
    }

    async fn with_modes(cli: AiCli, ids: &[(u128, TerminalMode)]) -> Self {
        let dirs: Vec<tempfile::TempDir> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
        let canonical = |n: usize| dirs[n].path().canonicalize().unwrap();
        let (bin, home, project, store) = (canonical(0), canonical(1), canonical(2), canonical(3));
        let (codex_home, data_home) = (home.join(".codex"), home.join(".local").join("share"));
        let config_dir = match cli {
            AiCli::OpenCode => {
                install_opencode(&bin);
                data_home.join("opencode")
            }
            _ => {
                install_codex(&bin, &codex_home);
                codex_home.clone()
            }
        };
        init_repo(&project);
        add_worktree(&project, "b");
        let mut path = vec![bin.clone()];
        path.extend(["/usr/bin", "/bin"].map(PathBuf::from));
        let env = Env::set(&[
            ("PATH", Some(std::env::join_paths(path).unwrap())),
            ("HOME", Some(home.clone().into())),
            ("CODEX_HOME", Some(codex_home.clone().into())),
            ("XDG_DATA_HOME", Some(data_home.into())),
            ("MICOLD_IMAGE_REFERENCE", None),
        ]);
        let sessions = ids
            .iter()
            .map(|(n, mode)| session(sid(*n), Some("b"), *mode, cli))
            .collect();
        JsonFileStore::at(store.join("projects.json"))
            .save(&Workspace {
                projects: vec![Project::new(project.clone(), true, Availability::Available)],
                active: Some(project.clone()),
                sessions: [(project.clone(), sessions)].into(),
                ..Default::default()
            })
            .unwrap();
        let state = open_state(&store);
        Self {
            cli,
            _env: env,
            bin,
            config_dir,
            project,
            store,
            state,
            _dirs: dirs,
        }
    }

    async fn start(&self, state: &Arc<DaemonState>, n: u128, mode: LaunchMode) {
        // Several of these tests run two sessions in one directory on purpose (feature 776, legacy
        // worktrees): the explicit request skips the occupancy refusal.
        assert!(micold_daemon::workspaces::ops::start_session(
            state,
            sid(n),
            mode,
            micold_core::sessions::occupancy::Additional::Yes
        )
        .await
        .unwrap());
    }

    fn binding(&self, n: u128) -> PathBuf {
        self.config_dir
            .join("micold-bindings")
            .join(sid(n).0.to_string())
    }

    /// The arguments the CLI is launched with to resume `conversation`.
    fn resume_line(&self, conversation: &str) -> String {
        match self.cli {
            AiCli::OpenCode => format!("--session {conversation}"),
            _ => format!("resume {conversation}"),
        }
    }

    fn argument_lines(&self) -> Vec<String> {
        std::fs::read_to_string(self.bin.join("args.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// How many conversations the stand-in CLI has recorded in its store.
    fn recorded_conversations(&self) -> usize {
        let count = |dir: &Path, ext: &str| {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == ext))
                .count()
        };
        match self.cli {
            AiCli::OpenCode => count(&self.bin.join("recorded"), "json"),
            _ => ["2026/10/09"]
                .iter()
                .map(|day| count(&self.config_dir.join("sessions").join(day), "jsonl"))
                .sum(),
        }
    }

    /// Put one conversation for worktree `b` in the CLI's store, as its stand-in would.
    fn record_conversation_of_a_stand_in(&self) {
        let cwd = self.project.join(".claude/worktrees/b");
        let (dir, name, content) = match self.cli {
            AiCli::OpenCode => (
                self.bin.join("recorded"),
                "ses_1.json".to_string(),
                format!(
                    r#"{{"id":"ses_1","title":"t","created":4102444800000,"updated":4102444800000,"directory":"{}"}}"#,
                    cwd.display()
                ),
            ),
            _ => {
                let id = "00000001-0000-4000-8000-000000000001";
                (
                    self.config_dir.join("sessions/2026/10/09"),
                    format!("rollout-2026-10-09T10-00-00-{id}.jsonl"),
                    format!(
                        "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":\"{}\"}}}}\n",
                        cwd.display()
                    ),
                )
            }
        };
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), content).unwrap();
    }

    async fn until(&self, what: &str, mut done: impl FnMut(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Wait for two binder polls that begin from now on, or for `session` to bind: a binder that
    /// takes a conversation stops polling.
    async fn until_polled_or_bound(&self, session: u128) {
        let seen = micold_daemon::platform::state::bind_polls_started();
        self.until("bind polls", |f| {
            f.binding(session).exists()
                || micold_daemon::platform::state::bind_polls_started() >= seen + 2
        })
        .await;
    }

    fn assert_unbound(&self, session: u128) {
        assert!(
            !self.binding(session).exists(),
            "session {session} bound {:?}",
            std::fs::read_to_string(self.binding(session))
        );
    }

    /// The stand-in CLI run outside the app, in the sessions' folder.
    fn run_outside(&self) -> std::process::Child {
        let command = match self.cli {
            AiCli::OpenCode => "opencode",
            _ => "codex",
        };
        std::process::Command::new(self.bin.join(command))
            .current_dir(self.project.join(".claude/worktrees/b"))
            .env("OUTSIDE", "1")
            .env_remove("MICOLD_BIND_FILE")
            .spawn()
            .unwrap()
    }

    fn stop(&self, state: &DaemonState, ids: &[u128]) {
        for n in ids {
            for pty in state.remove_session(sid(*n)) {
                let _ = pty.kill();
            }
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for n in 0..8 {
            if let Some(pty) = self.state.primary_pty(sid(n)) {
                let _ = pty.kill();
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_daemon_binds_after_spawn_and_a_restart_resumes_the_bound_conversation() {
    restart_resumes(AiCli::Codex).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_daemon_binds_an_opencode_conversation_and_a_restart_resumes_it() {
    restart_resumes(AiCli::OpenCode).await;
}

async fn restart_resumes(cli: AiCli) {
    let _guard = ENV.lock().await;
    let f = Fixture::new(cli, &[1]).await;
    f.start(&f.state, 1, LaunchMode::Fresh).await;
    f.until("the binding", |f| f.binding(1).exists()).await;
    let bound = std::fs::read_to_string(f.binding(1)).unwrap();
    assert!(!bound.trim().is_empty());
    assert_eq!(
        f.argument_lines(),
        vec![String::new()],
        "the first start is fresh"
    );

    // The service restarts: a new daemon over the same files resumes it.
    f.stop(&f.state, &[1]);
    let restarted = open_state(&f.store);
    f.start(&restarted, 1, LaunchMode::Resume).await;
    f.until("the resume", |f| f.argument_lines().len() == 2)
        .await;
    assert_eq!(f.argument_lines()[1], f.resume_line(bound.trim()));
    f.stop(&restarted, &[1]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bound_codex_session_is_named_from_its_first_turn() {
    named_from_first_turn(AiCli::Codex, "hello codex").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bound_opencode_session_is_named_from_its_first_turn() {
    named_from_first_turn(AiCli::OpenCode, "hello opencode").await;
}

/// The stand-in's first turn is the only place the name can come from: the session is unnamed
/// until the daemon has bound the conversation and asked the provider for its label.
async fn named_from_first_turn(cli: AiCli, first_turn: &str) {
    let _guard = ENV.lock().await;
    let f = Fixture::new(cli, &[1]).await;
    let label = |f: &Fixture| {
        f.state
            .sessions_for(&f.project)
            .into_iter()
            .find(|s| s.id == sid(1))
            .map(|s| s.title)
            .expect("the session is listed")
    };
    assert!(!matches!(
        label(&f),
        SessionLabel::Derived(_) | SessionLabel::Named(_)
    ));
    f.start(&f.state, 1, LaunchMode::Fresh).await;
    f.until("the binding", |f| f.binding(1).exists()).await;
    assert_eq!(f.state.recover_session_names(&f.project), 1);
    assert_eq!(label(&f), SessionLabel::Named(first_turn.to_string()));
    f.stop(&f.state, &[1]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sessions_in_one_directory_never_resume_each_others_conversation() {
    never_cross_resume(AiCli::Codex).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_opencode_sessions_in_one_directory_never_resume_each_others_conversation() {
    never_cross_resume(AiCli::OpenCode).await;
}

async fn never_cross_resume(cli: AiCli) {
    let _guard = ENV.lock().await;
    let f = Fixture::new(cli, &[1, 2]).await;
    // Both sessions run before either records a conversation. Without the hold, session 1's binder
    // could poll before session 2 started, bind the only conversation it saw and stop, and the
    // poll wait below then timed out on a loaded runner (#2761).
    let hold = f.bin.join("hold");
    std::fs::write(&hold, "").unwrap();
    f.start(&f.state, 1, LaunchMode::Fresh).await;
    f.start(&f.state, 2, LaunchMode::Fresh).await;
    f.until("both sessions running", |f| f.argument_lines().len() == 2)
        .await;
    std::fs::remove_file(&hold).unwrap();
    f.until("both conversations", |f| {
        f.argument_lines().len() == 2 && f.recorded_conversations() == 2
    })
    .await;
    // Each CLI is proven to own its conversation, so each session binds its own.
    f.until("both bindings", |f| {
        f.binding(1).exists() && f.binding(2).exists()
    })
    .await;
    let bound = [1, 2].map(|n| std::fs::read_to_string(f.binding(n)).unwrap());
    assert_ne!(bound[0], bound[1]);

    f.state.mark_live_sessions_interrupted();
    f.stop(&f.state, &[1, 2]);
    // One at a time, so each argument line is known to be its session's.
    for (n, conversation) in [1, 2].into_iter().zip(&bound) {
        let seen = f.argument_lines().len();
        f.start(&f.state, n, LaunchMode::Resume).await;
        f.until("the restart", |f| f.argument_lines().len() == seen + 1)
            .await;
        assert_eq!(f.argument_lines()[seen], f.resume_line(conversation));
    }
    f.stop(&f.state, &[1, 2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn closing_a_codex_session_does_not_hand_its_conversation_to_the_one_beside_it() {
    closed_peers_conversation_stays_unbound(AiCli::Codex).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn closing_an_opencode_session_does_not_hand_its_conversation_to_the_one_beside_it() {
    closed_peers_conversation_stays_unbound(AiCli::OpenCode).await;
}

/// Session 1 records a conversation and is closed before session 2 has one. Session 2 is then the
/// only unbound session and the conversation the only candidate, but its own CLI did not create
/// it (#2768).
async fn closed_peers_conversation_stays_unbound(cli: AiCli) {
    let _guard = ENV.lock().await;
    let f = Fixture::new(cli, &[1, 2]).await;
    // Neither stand-in records by itself: the test writes the one conversation there is.
    std::fs::write(f.bin.join("hold"), "").unwrap();
    f.start(&f.state, 1, LaunchMode::Fresh).await;
    f.start(&f.state, 2, LaunchMode::Fresh).await;
    f.until("both sessions running", |f| f.argument_lines().len() == 2)
        .await;
    f.record_conversation_of_a_stand_in();
    assert_eq!(f.recorded_conversations(), 1);

    f.stop(&f.state, &[1]);
    f.until_polled_or_bound(2).await;
    f.assert_unbound(2);
    f.stop(&f.state, &[2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_codex_session_does_not_take_a_new_conversation_of_its_bound_neighbour() {
    neighbours_new_conversation_stays_unbound(AiCli::Codex).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_opencode_session_does_not_take_a_new_conversation_of_its_bound_neighbour() {
    neighbours_new_conversation_stays_unbound(AiCli::OpenCode).await;
}

/// Session 1 is bound. Session 2 has no conversation yet when the user starts another one inside
/// session 1: it is the only new one in the folder, and it is not session 2's (#3217).
async fn neighbours_new_conversation_stays_unbound(cli: AiCli) {
    let _guard = ENV.lock().await;
    let f = Fixture::new(cli, &[1, 2]).await;
    f.start(&f.state, 1, LaunchMode::Fresh).await;
    f.until("session 1 bound", |f| f.binding(1).exists()).await;
    std::fs::write(f.bin.join("hold"), "").unwrap();
    f.start(&f.state, 2, LaunchMode::Fresh).await;
    f.until("session 2 running", |f| f.argument_lines().len() == 2)
        .await;
    std::fs::write(f.bin.join("again"), "").unwrap();
    f.until("the new conversation", |f| f.recorded_conversations() == 2)
        .await;
    f.until_polled_or_bound(2).await;
    f.assert_unbound(2);
    f.stop(&f.state, &[1, 2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_codex_session_does_not_take_a_conversation_started_outside_the_app() {
    outside_conversation_stays_unbound(AiCli::Codex).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_opencode_session_does_not_take_a_conversation_started_outside_the_app() {
    outside_conversation_stays_unbound(AiCli::OpenCode).await;
}

/// The CLI run by hand in the session's folder records the only new conversation there (#3217).
async fn outside_conversation_stays_unbound(cli: AiCli) {
    let _guard = ENV.lock().await;
    let f = Fixture::new(cli, &[1]).await;
    std::fs::write(f.bin.join("hold"), "").unwrap();
    f.start(&f.state, 1, LaunchMode::Fresh).await;
    f.until("the session running", |f| f.argument_lines().len() == 1)
        .await;
    let mut outside = f.run_outside();
    f.until("the outside conversation", |f| {
        f.recorded_conversations() == 1
    })
    .await;
    f.until_polled_or_bound(1).await;
    let taken = f.binding(1).exists();
    outside.kill().unwrap();
    outside.wait().unwrap();
    assert!(!taken, "the session took the outside conversation");
    f.stop(&f.state, &[1]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shell_session_beside_it_does_not_hold_the_binding_back() {
    let _guard = ENV.lock().await;
    let f = Fixture::with_modes(
        AiCli::Codex,
        &[(1, TerminalMode::AiCli), (2, TerminalMode::Regular)],
    )
    .await;
    f.start(&f.state, 2, LaunchMode::Fresh).await;
    f.start(&f.state, 1, LaunchMode::Fresh).await;
    f.until("the binding", |f| f.binding(1).exists()).await;
    f.stop(&f.state, &[1, 2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn closing_a_session_leaves_the_archive_marker_beside_the_binding() {
    archive_marker(AiCli::Codex).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn closing_an_opencode_session_leaves_the_archive_marker_beside_the_binding() {
    archive_marker(AiCli::OpenCode).await;
}

async fn archive_marker(cli: AiCli) {
    let _guard = ENV.lock().await;
    let f = Fixture::new(cli, &[1]).await;
    let mut catalog = Catalog::load(
        Box::new(JsonFileStore::at(f.store.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(f.store.join("settings.json"))),
    );
    catalog.archive_session(sid(1)).unwrap();
    assert!(f
        .config_dir
        .join("micold-bindings")
        .join(format!("{}.archived", sid(1).0))
        .exists());
    assert!(
        !f.config_dir.join("sessions").exists() && !f.bin.join("recorded").exists(),
        "the CLI store is untouched"
    );
}
