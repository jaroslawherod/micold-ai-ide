//! #2248: a session started by a work order commits as the order's `git_identity` (2126 FR-023),
//! git never invents an author when none resolves, and the session is told where it fails.
//!
//! Each case sends a real `Session` work order over a connection, takes the environment the
//! daemon gives the session it started (`shell_env_for`, which holds the task's `GIT_CONFIG_*`
//! block) and runs a real `git commit` in the worktree under it. The environment is hermetic: an
//! empty `HOME`, no system or XDG configuration, no author variables.
// unix-only: a real `git commit` in a shell environment with an empty `HOME` and a `sh` stand-in.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Once};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::coordination::work_order::{build_work_order, OrderRequest, TaskId};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, OperationResult, SessionDefinition,
};
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::AiCli;
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::{GitIdentity, ProjectEntry, ProjectTokenChoice};
use micold_core::workspaces::store::FakeProjectStore;
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

#[path = "support/conn.rs"]
mod conn;
use conn::connect;

const BOUND: Duration = Duration::from_secs(20);

/// `PATH` is process-wide: the cases run one at a time.
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static HERMETIC: Once = Once::new();

/// The daemon's own environment has no git identity source: its probe sees what a pod sees.
fn hermetic_process() {
    HERMETIC.call_once(|| {
        let home = tempfile::tempdir().unwrap().keep();
        std::env::set_var("HOME", home);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        for name in [
            "XDG_CONFIG_HOME",
            "GIT_CONFIG_GLOBAL",
            "GIT_AUTHOR_NAME",
            "GIT_AUTHOR_EMAIL",
            "GIT_COMMITTER_NAME",
            "GIT_COMMITTER_EMAIL",
            "EMAIL",
        ] {
            std::env::remove_var(name);
        }
    });
}

fn git(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// What a case saw.
struct Seen {
    env: BTreeMap<String, String>,
    committed: bool,
    author: String,
}

/// Send a `Session` work order for `identity` and commit in the session's environment, with
/// `shared_copy` as the global git file the way a pod's `GIT_CONFIG_GLOBAL` names it.
async fn commit_in_order_session(identity: Option<GitIdentity>, shared_copy: Option<&str>) -> Seen {
    hermetic_process();
    let _guard = LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    let claude = bin.path().join("claude");
    std::fs::write(&claude, "#!/bin/sh\nexec cat > /dev/null\n").unwrap();
    std::fs::set_permissions(&claude, PermissionsExt::from_mode(0o755)).unwrap();
    let saved = std::env::var_os("PATH");
    std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.path().display()));

    // A repository with no identity of its own, so only the session's environment can supply one.
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    git(project.path(), &["init", "-q", "-b", "main"]);
    git(
        project.path(),
        &[
            "-c",
            "user.name=root",
            "-c",
            "user.email=root@root.test",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "root",
        ],
    );
    git(
        project.path(),
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    let workspace = Workspace {
        projects: vec![Project::new(
            project.path().to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project.path().to_path_buf()),
        ..Default::default()
    };
    let catalog = Catalog::load(
        Box::new(FakeProjectStore::loaded(workspace)),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    );
    let state = Arc::new(DaemonState::new(catalog));
    let mut client = connect(&state).await;

    let mut entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    entry.git_identity = identity;
    let built = build_work_order(
        &entry,
        &ProjectTokenChoice::None,
        OrderRequest {
            task_id: TaskId::generate(),
            branch: "7-identity".into(),
            mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
            issue: None,
            session: Some(SessionDefinition::new(AiCli::ClaudeCode, None)),
        },
    )
    .unwrap();
    client
        .send(Frame::Control(ClientMsg::WorkOrder {
            req: 1,
            project: project.path().to_path_buf(),
            order: Box::new(built.order),
        }))
        .await
        .unwrap();
    tokio::time::timeout(BOUND, async {
        loop {
            match client.next().await.expect("stream open").unwrap() {
                Frame::Control(DaemonMsg::OperationOk {
                    req: 1,
                    result: OperationResult::WorktreeCreated { .. },
                }) => return,
                Frame::Control(DaemonMsg::OperationError {
                    req: 1, message, ..
                }) => {
                    panic!("the order was refused: {message}")
                }
                _ => continue,
            }
        }
    })
    .await
    .expect("the order is answered");

    let cwd: PathBuf = project.path().join(".claude/worktrees/7-identity");
    let env: BTreeMap<String, String> = state.shell_env_for(&cwd).into_iter().collect();
    let home = tempfile::tempdir().unwrap();
    let mut commit = Command::new("git");
    commit
        .args(["commit", "-q", "--allow-empty", "-m", "x"])
        .current_dir(&cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .envs(&env);
    if let Some(copy) = shared_copy {
        let file = home.path().join("shared.gitconfig");
        std::fs::write(&file, copy).unwrap();
        commit.env("GIT_CONFIG_GLOBAL", &file);
    }
    let committed = commit.output().unwrap().status.success();
    let log = git(&cwd, &["log", "-1", "--format=%an,%ae"]);
    let author = String::from_utf8_lossy(&log.stdout).trim().to_owned();

    for session in state.sessions_for(project.path()) {
        for pty in state.remove_session(session.id) {
            let _ = pty.kill();
        }
    }
    match saved {
        Some(path) => std::env::set_var("PATH", path),
        None => std::env::remove_var("PATH"),
    }
    Seen {
        env,
        committed,
        author,
    }
}

fn ada() -> GitIdentity {
    GitIdentity {
        name: "Ada L".into(),
        email: "ada@example.org".into(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_commits_as_the_orders_git_identity() {
    let seen = commit_in_order_session(Some(ada()), None).await;
    assert!(seen.committed, "git commit failed: {:?}", seen.env);
    assert_eq!(seen.author, "Ada L,ada@example.org");
    assert!(
        seen.env
            .get("MICOLD_GIT_IDENTITY_MISSING")
            .is_none_or(String::is_empty),
        "{:?}",
        seen.env
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_any_identity_git_does_not_invent_one_and_the_session_is_told() {
    let seen = commit_in_order_session(None, None).await;
    assert!(!seen.committed, "git invented an author: {}", seen.author);
    let notice = seen.env.get("MICOLD_GIT_IDENTITY_MISSING");
    assert!(notice.is_some_and(|m| !m.is_empty()), "{:?}", seen.env);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_shared_copy_is_used_without_an_order_identity_and_the_order_beats_it() {
    let copy = "[user]\n\tname = Shared\n\temail = shared@example.org\n";
    let shared = commit_in_order_session(None, Some(copy)).await;
    assert!(shared.committed, "{:?}", shared.env);
    assert_eq!(shared.author, "Shared,shared@example.org");
    let ordered = commit_in_order_session(Some(ada()), Some(copy)).await;
    assert!(ordered.committed, "{:?}", ordered.env);
    assert_eq!(ordered.author, "Ada L,ada@example.org");
}

/// A repository with no identity of its own, and a daemon that knows it.
struct Fixture {
    project: tempfile::TempDir,
    _store: tempfile::TempDir,
    state: Arc<DaemonState>,
}

fn fixture() -> Fixture {
    hermetic_process();
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    git(project.path(), &["init", "-q", "-b", "main"]);
    git(
        project.path(),
        &[
            "-c",
            "user.name=root",
            "-c",
            "user.email=root@root.test",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "root",
        ],
    );
    git(
        project.path(),
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    let workspace = Workspace {
        projects: vec![Project::new(
            project.path().to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project.path().to_path_buf()),
        ..Default::default()
    };
    let catalog = Catalog::load(
        Box::new(FakeProjectStore::loaded(workspace)),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    );
    Fixture {
        project,
        _store: store,
        state: Arc::new(DaemonState::new(catalog)),
    }
}

/// `git commit` in `cwd` under the daemon's environment for a session there; the author, if any.
fn commit_author(state: &DaemonState, cwd: &Path) -> Option<String> {
    let env: BTreeMap<String, String> = state.shell_env_for(cwd).into_iter().collect();
    let home = tempfile::tempdir().unwrap();
    let done = Command::new("git")
        .args(["commit", "-q", "--allow-empty", "-m", "x"])
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .envs(&env)
        .output()
        .unwrap();
    done.status.success().then(|| {
        let log = git(cwd, &["log", "-1", "--format=%an,%ae"]);
        String::from_utf8_lossy(&log.stdout).trim().to_owned()
    })
}

/// Send a location order (no token, no upstreams) for the project's checkout and wait for its ack.
async fn send_location_order(fx: &Fixture, identity: Option<GitIdentity>) -> TaskId {
    send_order_for(fx, identity, false).await
}

/// [`send_location_order`]; with `another`, for work of another project on this repository.
async fn send_order_for(fx: &Fixture, identity: Option<GitIdentity>, another: bool) -> TaskId {
    let mut client = connect(&fx.state).await;
    let mut entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    entry.git_identity = identity;
    let task = TaskId::generate();
    let mut built = micold_core::coordination::work_order::build_location_order(
        &entry,
        &ProjectTokenChoice::None,
        task.clone(),
        "",
    )
    .unwrap();
    built.order.for_another_project = another;
    client
        .send(Frame::Control(ClientMsg::WorkOrder {
            req: 1,
            project: fx.project.path().to_path_buf(),
            order: Box::new(built.order),
        }))
        .await
        .unwrap();
    tokio::time::timeout(BOUND, async {
        loop {
            match client.next().await.expect("stream open").unwrap() {
                Frame::Control(DaemonMsg::OperationOk { req: 1, .. }) => return,
                Frame::Control(DaemonMsg::OperationError {
                    req: 1, message, ..
                }) => panic!("refused: {message}"),
                _ => continue,
            }
        }
    })
    .await
    .expect("the order is answered");
    task
}

/// Review A F1/F3: a location order carrying only the author is held, and its sessions commit as
/// it with no `GIT_CONFIG_*` block of the order's own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_tokenless_location_order_with_an_identity_is_held_and_commits_as_it() {
    let fx = fixture();
    let task = send_location_order(&fx, Some(ada())).await;
    let cwd = fx.project.path().to_path_buf();
    assert_eq!(fx.state.task_at(&cwd), Some(task));
    let env: BTreeMap<String, String> = fx.state.shell_env_for(&cwd).into_iter().collect();
    assert!(!env.keys().any(|k| k.starts_with("GIT_CONFIG")), "{env:?}");
    assert_eq!(
        commit_author(&fx.state, &cwd).as_deref(),
        Some("Ada L,ada@example.org")
    );
}

/// Review A F2: a session started with no order (MCP `create_session`, the sidebar) commits as
/// the author of the project's last order.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_with_no_order_commits_as_the_projects_last_identity() {
    let fx = fixture();
    let cwd = fx.project.path().to_path_buf();
    assert_eq!(commit_author(&fx.state, &cwd), None, "no identity yet");
    let task = send_location_order(&fx, Some(ada())).await;
    fx.state.end_task(&task);
    assert_eq!(fx.state.task_at(&cwd), None, "no task holds the checkout");
    assert_eq!(
        commit_author(&fx.state, &cwd).as_deref(),
        Some("Ada L,ada@example.org")
    );
}

/// #2816: work of another project on this repository has that project's author, which is not the
/// author of the sessions that start here with no order.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_order_for_another_projects_work_does_not_set_the_repositorys_author() {
    let fx = fixture();
    let cwd = fx.project.path().to_path_buf();
    let grace = GitIdentity {
        name: "Grace H".into(),
        email: "grace@example.org".into(),
    };
    for (own, seen) in [(None, None), (Some(ada()), Some("Ada L,ada@example.org"))] {
        let task = send_location_order(&fx, own).await;
        fx.state.end_task(&task);
        let task = send_order_for(&fx, Some(grace.clone()), true).await;
        assert_eq!(
            commit_author(&fx.state, &cwd).as_deref(),
            Some("Grace H,grace@example.org"),
            "the work itself"
        );
        fx.state.end_task(&task);
        assert_eq!(commit_author(&fx.state, &cwd).as_deref(), seen);
    }
}
